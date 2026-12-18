//! Background LCU worker: discovers the client, subscribes to its WebSocket,
//! refreshes whenever an event arrives (with a slow fallback poll), performs
//! optional actions such as auto-accepting a ready check, and pushes immutable
//! snapshots to the UI. While no client is reachable the snapshot stays empty
//! so the UI can show a connect screen instead of stale or demo stats.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use flume::{Receiver, RecvTimeoutError, Sender};

use crate::assets;
use crate::client::LcuClient;
use crate::discovery::{self, ClientInfo};
#[cfg(test)]
use crate::mock;
use crate::models::{
    ChampSelectInfo, ChampSelectLive, HonorBallot, HonorCandidate, LiveGameInfo, MatchSummary, RankedEntry,
    ReadyCheckInfo, Summoner, phase_label, unranked_queue_entries,
};
use crate::ws::{self, WsEvent, WsEventKind};

/// Whether a snapshot came from the real client or from bundled demo data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Live,
    Demo,
}

/// Everything the first screen needs, in one immutable value.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub origin: Origin,
    /// Present only while a client is reachable.
    pub info: Option<ClientInfo>,
    pub summoner: Summoner,
    /// LCU shard/platform id (e.g. `NJ100`), empty while disconnected.
    pub platform_id: String,
    /// Raw LCU phase ("None", "Lobby", "ChampSelect"…).
    pub phase: String,
    pub matches: Vec<MatchSummary>,
    /// Short explanation shown under the connection badge.
    pub note: String,
    /// True while the WebSocket event subscription is active.
    pub ws_connected: bool,
    /// Whether auto-accept is enabled.
    pub auto_accept: bool,
    /// Result of the last automatic action, empty when none happened yet.
    pub action_note: String,
    /// Cached profile icon for the current summoner.
    pub profile_icon: Option<PathBuf>,
    /// Cached champion icons keyed by champion id.
    pub champion_icons: HashMap<u32, PathBuf>,
    /// Read-only champion-select helper data (only while phase == "ChampSelect").
    pub champ_select: Option<ChampSelectInfo>,
    /// Lightweight live champion-select state for the side mini window.
    pub champ_live: Option<ChampSelectLive>,
    /// Current lobby / champion-select / running-game roster with recent form.
    pub live_game: Option<LiveGameInfo>,
    /// Ready-check panel state (only while phase == "ReadyCheck").
    pub ready_check: Option<ReadyCheckInfo>,
    /// Solo and flex standing for the current season (always two entries).
    pub ranked: Vec<RankedEntry>,
}

impl Snapshot {
    pub fn connected(&self) -> bool {
        self.origin == Origin::Live && self.info.is_some()
    }

    pub fn phase_label(&self) -> &'static str {
        phase_label(&self.phase)
    }

    pub fn wins(&self) -> usize {
        self.matches.iter().filter(|m| m.win).count()
    }

    /// Win rate in percent (0..=100); 0 for no games.
    pub fn win_rate(&self) -> f32 {
        if self.matches.is_empty() {
            0.0
        } else {
            self.wins() as f32 * 100.0 / self.matches.len() as f32
        }
    }

    /// Average KDA over all listed games.
    pub fn avg_kda(&self) -> f32 {
        if self.matches.is_empty() {
            0.0
        } else {
            self.matches.iter().map(MatchSummary::kda).sum::<f32>() / self.matches.len() as f32
        }
    }
}

/// Commands sent to the worker: from the UI, or from the WebSocket listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceCmd {
    /// Skip the wait and probe/refresh immediately.
    RefreshNow,
    /// Turn automatic ready-check acceptance on or off.
    SetAutoAccept(bool),
    /// Turn automatic post-game honor on or off.
    SetAutoHonor(bool),
    /// Internal: an event from the LCU WebSocket listener.
    WsEvent(WsEvent),
}

/// Spawn the worker thread. Snapshots are sent only when they change.
///
/// `internal` should be a clone of the sender paired with `commands`; the
/// WebSocket listener uses it to wake the worker on events.
pub fn spawn_service(
    events: Sender<Snapshot>,
    commands: Receiver<ServiceCmd>,
    internal: Sender<ServiceCmd>,
) -> Option<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("air-lcu".to_owned())
        .spawn(move || run_loop(&events, &commands, &internal))
        .ok()
}

/// Live WebSocket listener plus its cancellation flag.
struct WsState {
    generation: u64,
    info: ClientInfo,
    cancel: Arc<AtomicBool>,
}

fn run_loop(events: &Sender<Snapshot>, commands: &Receiver<ServiceCmd>, internal: &Sender<ServiceCmd>) {
    let mut last: Option<Snapshot> = None;
    let mut cached_matches: Vec<MatchSummary> = Vec::new();
    let mut cached_ranked: Vec<RankedEntry> = Vec::new();
    let mut cached_puuid = String::new();
    let mut cached_platform = String::new();
    let mut platform_owner = String::new();
    let mut ticks_since_matches = 0_u32;
    let mut auto_accept = false;
    let mut auto_honor = false;
    let mut honor_handled_game = 0_i64;
    let mut ready_check_done = false;
    let mut action_note = String::new();
    let mut ws_state: Option<WsState> = None;
    let mut ws_connected = false;
    let mut icon_tick = 0_u32;
    let mut icon_backoff: HashMap<u32, u32> = HashMap::new();
    let mut cached_champ_select: Option<ChampSelectInfo> = None;
    let mut cs_team_key = String::new();
    let mut cs_tick = 0_u32;
    let mut cs_refresh = true;
    let mut last_phase = String::new();
    let mut live_cache: HashMap<String, LivePlayerCache> = HashMap::new();
    let mut history_retry_left = 0_u32;
    let mut last_matches_id = 0_i64;
    let mut last_history_fetch: Option<std::time::Instant> = None;
    // A just-finished match surfaced from EOG stats / a teammate's list before
    // the local player's own match-history product catches up.
    let mut injected_match: Option<MatchSummary> = None;
    // Puuids of the last live roster, used to probe teammates' match lists.
    let mut last_roster_puuids: Vec<String> = Vec::new();

    loop {
        let tick = icon_tick;
        icon_tick = icon_tick.wrapping_add(1);
        let mut is_live = false;
        let mut live_retry = false;
        let mut honor_retry = false;
        // Why this pass has no live data; None means "no client seen at all".
        let mut offline_note: Option<String> = None;

        match discovery::discover_detailed() {
            Ok(info) => {
                // (Re)start the WebSocket listener whenever the address changes.
                let same_endpoint = ws_state
                    .as_ref()
                    .is_some_and(|state| state.info.port == info.port && state.info.token == info.token);
                if !same_endpoint {
                    if let Some(old) = ws_state.take() {
                        old.cancel.store(true, Ordering::Relaxed);
                    }
                    ws_connected = false;
                    let generation = next_generation();
                    let cancel = Arc::new(AtomicBool::new(false));
                    if ws::spawn_listener(info.clone(), generation, cancel.clone(), internal.clone()).is_some() {
                        ws_state = Some(WsState { generation, info: info.clone(), cancel });
                    }
                }

                match LcuClient::new(info.clone()) {
                    Ok(client) => {
                        match read_live(
                            &client,
                            &mut cached_puuid,
                            &mut cached_matches,
                            &mut cached_ranked,
                            &mut ticks_since_matches,
                            &mut last_phase,
                            &mut history_retry_left,
                            &mut last_matches_id,
                            &mut last_history_fetch,
                            &mut injected_match,
                            &last_roster_puuids,
                            &cached_platform,
                        ) {
                            Ok((mut summoner, phase)) => {
                                is_live = true;
                                ticks_since_matches = ticks_since_matches.saturating_add(1);
                                if cached_puuid != platform_owner {
                                    platform_owner = cached_puuid.clone();
                                    cached_platform = client.platform_id().unwrap_or_default();
                                }
                                if let Some(server) = crate::sgp::server_for_platform(&cached_platform) {
                                    summoner.server = server.id.to_owned();
                                } else {
                                    summoner.server.clear();
                                }

                                // Auto-accept: once per ready check. The ready-check panel
                                // state is refreshed on every pass while it is up.
                                let ready_check = if phase == "ReadyCheck" {
                                    if auto_accept && !ready_check_done {
                                        ready_check_done = true;
                                        action_note = match client.accept_ready_check() {
                                            Ok(()) => "已自动接受对局".to_owned(),
                                            Err(error) => format!("自动接受失败：{error}"),
                                        };
                                    }
                                    client.ready_check().ok()
                                } else {
                                    ready_check_done = false;
                                    None
                                };

                                // Auto-honor after a finished game: honor teammates by KDA
                                // once the client publishes the post-game ballot.
                                let honor_phase = matches!(
                                    phase.as_str(),
                                    "WaitingForStats" | "PreEndOfGame" | "EndOfGame"
                                );
                                if auto_honor && (honor_phase || history_retry_left > 0) {
                                    match client.honor_ballot() {
                                        Ok(ballot) if ballot.game_id > 0 && ballot.game_id != honor_handled_game => {
                                            let game_id = ballot.game_id;
                                            match auto_honor_ballot(&client, &ballot, &cached_platform) {
                                                Ok(summary) => {
                                                    log::info!("[自动点赞] 对局 {game_id} 完成：{summary}");
                                                    honor_handled_game = game_id;
                                                }
                                                Err(error) => {
                                                    log::warn!("[自动点赞] 对局 {game_id} 失败：{error}");
                                                    honor_retry = honor_phase;
                                                }
                                            }
                                        }
                                        Ok(ballot) if ballot.game_id > 0 && ballot.game_id == honor_handled_game => {}
                                        Ok(_) => {
                                            if honor_phase {
                                                honor_retry = true;
                                            }
                                        }
                                        Err(error) => {
                                            log::debug!("[自动点赞] 读取点赞选票失败：{error}");
                                            if honor_phase {
                                                honor_retry = true;
                                            }
                                        }
                                    }
                                }

                                // Champion-select data: the lightweight live state (bench,
                                // rerolls, skins, phase) is fetched on every pass so the mini
                                // window stays responsive; the heavier per-player recent form
                                // is fetched when the team changes or every 8 passes, then
                                // patched with the newest picks.
                                let mut champ_live: Option<ChampSelectLive> = None;
                                if phase == "ChampSelect" {
                                    let live = client.champ_select_live().ok();
                                    if live.as_ref().is_some_and(|state| state.is_spectating) {
                                        cached_champ_select = None;
                                    } else {
                                        let team_key = live
                                            .as_ref()
                                            .map(|state| {
                                                let mut parts: Vec<String> = state
                                                    .my_team
                                                    .iter()
                                                    .map(|slot| format!("{}:{}", slot.cell_id, slot.summoner_id))
                                                    .collect();
                                                parts.sort();
                                                parts.join(",")
                                            })
                                            .unwrap_or_default();
                                        let team_changed = !team_key.is_empty() && team_key != cs_team_key;
                                        if cached_champ_select.is_none() || team_changed || cs_refresh || cs_tick % 8 == 0 {
                                            if let Ok(info) = client.champ_select_info() {
                                                if !info.teammates.is_empty() {
                                                    cached_champ_select = Some(info);
                                                }
                                            }
                                            if !team_key.is_empty() {
                                                cs_team_key = team_key;
                                            }
                                        }
                                        if let (Some(info), Some(state)) = (cached_champ_select.as_mut(), &live) {
                                            info.sync_from_live(state);
                                        }
                                        champ_live = live;
                                    }
                                    cs_tick = cs_tick.saturating_add(1);
                                } else {
                                    cached_champ_select = None;
                                    cs_team_key.clear();
                                    cs_tick = 0;
                                }
                                cs_refresh = false;

                                // Current match roster: lobby / champion select / running game.
                                // Player profiles are cached per puuid for the duration of the
                                // session; leaving the live phase drops the cache.
                                let live_phase = matches!(
                                    phase.as_str(),
                                    "Lobby" | "Matchmaking" | "ReadyCheck" | "ChampSelect" | "GameStart" | "InProgress" | "Reconnect"
                                );
                                let live_game = if live_phase {
                                    match client.live_roster(&phase, &summoner.puuid) {
                                        Ok(mut game) => {
                                            live_retry = enrich_live_game(&client, &mut game, &mut live_cache, &cached_platform);
                                            Some(game)
                                        }
                                        Err(error) => {
                                            log::warn!("[对局查询] 读取当前对局名单失败: {error}");
                                            None
                                        }
                                    }
                                } else {
                                    // Keep the just-finished game's roster around:
                                    // teammates' match lists update before our own
                                    // cached product, so their ids help detect the
                                    // finished game.
                                    if !live_cache.is_empty() {
                                        let mut puuids: Vec<String> = live_cache
                                            .values()
                                            .map(|entry| entry.puuid.trim().to_owned())
                                            .filter(|puuid| !puuid.is_empty() && puuid != &summoner.puuid)
                                            .collect();
                                        puuids.sort();
                                        puuids.dedup();
                                        if !puuids.is_empty() {
                                            last_roster_puuids = puuids;
                                        }
                                    }
                                    live_cache.clear();
                                    None
                                };

                                let snapshot = live_snapshot(
                                    &info, &summoner, &phase, &cached_platform, &cached_matches, &cached_ranked,
                                    ws_connected, auto_accept, &action_note, &cached_champ_select, &champ_live,
                                    &live_game, &ready_check,
                                );
                                push_if_changed(events, &mut last, snapshot.clone());

                                // Fetch a few missing icons, then push an updated snapshot if any arrived.
                                if fetch_missing_icons(Some(&client), &summoner, &cached_matches, tick, &mut icon_backoff) {
                                    let mut updated = snapshot;
                                    (updated.profile_icon, updated.champion_icons) = collect_icons(&summoner, &cached_matches);
                                    push_if_changed(events, &mut last, updated);
                                }
                            }
                            Err(error) => {
                                cached_matches.clear();
                                cached_ranked.clear();
                                cached_puuid.clear();
                                cached_champ_select = None;
                                live_cache.clear();
                                last_phase.clear();
                                history_retry_left = 0;
                                last_matches_id = 0;
                                last_history_fetch = None;
                                injected_match = None;
                                cs_team_key.clear();
                                offline_note = Some(format!("已发现客户端但连接失败：{error}"));
                                stop_ws(&mut ws_state, &mut ws_connected);
                            }
                        }
                    }
                    Err(error) => {
                        offline_note = Some(format!("无法创建 LCU 客户端：{error}"));
                        stop_ws(&mut ws_state, &mut ws_connected);
                    }
                }
            }
            Err(failure) => {
                offline_note = Some(failure.hint().to_owned());
                stop_ws(&mut ws_state, &mut ws_connected);
            }
        }

        if !is_live {
            ticks_since_matches = 0;
            cached_champ_select = None;
            live_cache.clear();
            last_phase.clear();
            history_retry_left = 0;
            last_matches_id = 0;
            last_history_fetch = None;
            injected_match = None;
            cs_team_key.clear();
            cs_tick = 0;
            cs_refresh = true;
            let note = offline_note.unwrap_or_else(|| "未检测到运行中的客户端，请启动 WeGame 或英雄联盟客户端".to_owned());
            // No demo matches while disconnected: the UI shows a connect screen
            // with quick-launch buttons instead of any match history.
            let snapshot = Snapshot {
                origin: Origin::Demo,
                info: None,
                summoner: Summoner::default(),
                platform_id: String::new(),
                phase: "None".to_owned(),
                matches: Vec::new(),
                note,
                ws_connected: false,
                auto_accept,
                action_note: action_note.clone(),
                profile_icon: None,
                champion_icons: HashMap::new(),
                champ_select: None,
                champ_live: None,
                live_game: None,
                ready_check: None,
                ranked: unranked_queue_entries(),
            };
            push_if_changed(events, &mut last, snapshot);
        }

        // Event-driven while the WebSocket is up; slow safety poll otherwise.
        let wait = if is_live && (history_retry_left > 0 || !ws_connected || live_retry || honor_retry) {
            Duration::from_secs(2)
        } else if is_live {
            Duration::from_secs(20)
        } else {
            Duration::from_secs(4)
        };
        match commands.recv_timeout(wait) {
            Ok(ServiceCmd::RefreshNow) => {
                ticks_since_matches = 0;
                cs_refresh = true;
                live_cache.clear();
                // Keep polling briefly: the client's history product can lag
                // a little behind the end-of-game phase.
                history_retry_left = history_retry_left.max(8);
            }
            Ok(ServiceCmd::SetAutoAccept(enabled)) => {
                auto_accept = enabled;
                if !enabled {
                    ready_check_done = false;
                }
            }
            Ok(ServiceCmd::SetAutoHonor(enabled)) => {
                auto_honor = enabled;
            }
            Ok(ServiceCmd::WsEvent(event)) => {
                let current = ws_state.as_ref().is_some_and(|state| state.generation == event.generation);
                if current {
                    match event.kind {
                        WsEventKind::Connected => ws_connected = true,
                        WsEventKind::Disconnected => ws_connected = false,
                        // Events only wake the loop; every pass re-reads the live
                        // champion-select / ready-check state it cares about.
                        WsEventKind::GameflowPhase(_)
                        | WsEventKind::SessionUpdate
                        | WsEventKind::ChampSelectUpdate
                        | WsEventKind::ReadyCheck => {}
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// Honor teammates from the post-game ballot: spend every available vote on
/// non-bot allies sorted by KDA (kills + assists / deaths) high to low.
fn auto_honor_ballot(client: &LcuClient, ballot: &HonorBallot, platform: &str) -> Result<String, String> {
    let votes = ballot.vote_pool.votes;
    if votes == 0 {
        return Ok("当前没有可用票数".to_owned());
    }
    let allies: Vec<&HonorCandidate> = ballot
        .eligible_allies
        .iter()
        .filter(|candidate| !candidate.bot_player && !candidate.puuid.trim().is_empty())
        .collect();
    if allies.is_empty() {
        client
            .complete_honor_ballot()
            .map_err(|error| format!("提交点赞选票失败：{error}"))?;
        return Ok("没有可点赞的队友".to_owned());
    }
    let stats = honor_kda_map(client, ballot.game_id, platform);
    let mut ranked: Vec<(usize, f32, String, &HonorCandidate)> = allies
        .into_iter()
        .enumerate()
        .map(|(index, candidate)| {
            let key = candidate.puuid.trim().to_ascii_lowercase();
            let (kda, name) = stats.get(&key).cloned().unwrap_or_else(|| (0.0, String::new()));
            (index, kda, name, candidate)
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    let picked: Vec<(usize, f32, String, &HonorCandidate)> = ranked.into_iter().take(votes as usize).collect();
    let mut labels: Vec<String> = Vec::new();
    for (_, kda, name, candidate) in &picked {
        client
            .honor_player(&candidate.puuid)
            .map_err(|error| format!("给 {} 点赞失败：{error}", honor_label(name, &candidate.puuid)))?;
        labels.push(format!("{}（KDA {:.2}）", honor_label(name, &candidate.puuid), kda));
    }
    client
        .complete_honor_ballot()
        .map_err(|error| format!("提交点赞选票失败：{error}"))?;
    Ok(format!("票数 {votes}，已点赞 {} 人：{}", labels.len(), labels.join("、")))
}

fn honor_label(name: &str, puuid: &str) -> String {
    let name = name.trim();
    if !name.is_empty() {
        return name.to_owned();
    }
    puuid.chars().take(8).collect()
}

/// KDA lookup for honor candidates: LCU match detail first, SGP fallback.
fn honor_kda_map(client: &LcuClient, game_id: i64, platform: &str) -> HashMap<String, (f32, String)> {
    let detail = client.match_detail(game_id, "").ok().or_else(|| {
        let server = crate::sgp::server_for_platform(platform)?;
        let sgp = crate::sgp::SgpClient::from_lcu(client).ok()?;
        sgp.game_detail(server, game_id, "").ok()
    });
    let mut map = HashMap::new();
    if let Some(detail) = detail {
        for player in &detail.players {
            let key = player.puuid.trim().to_ascii_lowercase();
            if key.is_empty() {
                continue;
            }
            let kda = (player.kills + player.assists) as f32 / player.deaths.max(1) as f32;
            map.entry(key).or_insert((kda, player.name.clone()));
        }
    }
    map
}

/// Generations only need to be unique inside this process; the worker keeps
/// incrementing, so a plain counter starting from the current time is enough.
fn next_generation() -> u64 {
    use std::sync::atomic::AtomicU64;
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

fn stop_ws(ws_state: &mut Option<WsState>, ws_connected: &mut bool) {
    if let Some(state) = ws_state.take() {
        state.cancel.store(true, Ordering::Relaxed);
    }
    *ws_connected = false;
}

#[allow(clippy::too_many_arguments)]
fn live_snapshot(
    info: &ClientInfo,
    summoner: &Summoner,
    phase: &str,
    platform_id: &str,
    matches: &[MatchSummary],
    ranked: &[RankedEntry],
    ws_connected: bool,
    auto_accept: bool,
    action_note: &str,
    champ_select: &Option<ChampSelectInfo>,
    champ_live: &Option<ChampSelectLive>,
    live_game: &Option<LiveGameInfo>,
    ready_check: &Option<ReadyCheckInfo>,
) -> Snapshot {
    let (profile_icon, champion_icons) = collect_icons(summoner, matches);
    Snapshot {
        origin: Origin::Live,
        info: Some(info.clone()),
        summoner: summoner.clone(),
        platform_id: platform_id.to_owned(),
        phase: phase.to_owned(),
        matches: matches.to_vec(),
        note: String::new(),
        ws_connected,
        auto_accept,
        action_note: action_note.to_owned(),
        profile_icon,
        champion_icons,
        champ_select: champ_select.clone(),
        champ_live: champ_live.clone(),
        live_game: live_game.clone(),
        ready_check: ready_check.clone(),
        ranked: if ranked.is_empty() { unranked_queue_entries() } else { ranked.to_vec() },
    }
}

fn push_if_changed(events: &Sender<Snapshot>, last: &mut Option<Snapshot>, snapshot: Snapshot) {
    if last.as_ref() != Some(&snapshot) {
        let _ = events.send(snapshot.clone());
        *last = Some(snapshot);
    }
}

/// Whether a gameflow phase change means the finished game should now appear in
/// the match history / ranked standing. True whenever a running game leaves the
/// in-game phases (InProgress / Reconnect / GameStart) or the settlement chain
/// advances (WaitingForStats → PreEndOfGame → EndOfGame → None / Lobby), so the
/// overview refreshes as soon as stats become available without waiting for the
/// regular 8-tick poll.
fn phase_needs_history_refresh(prev: &str, next: &str) -> bool {
    if prev == next || next.is_empty() {
        return false;
    }
    let in_game = |phase: &str| matches!(phase, "InProgress" | "Reconnect" | "GameStart");
    let settling = |phase: &str| matches!(phase, "WaitingForStats" | "PreEndOfGame" | "EndOfGame");
    (in_game(prev) || settling(prev)) && !in_game(next)
}

/// Cached profile / ranked / recent-form data of one current-match player.
#[derive(Default, Clone)]
struct LivePlayerCache {
    name: String,
    puuid: String,
    profile_icon_id: i64,
    level: u32,
    ranked: Vec<RankedEntry>,
    matches: Vec<MatchSummary>,
    /// False while any lookup failed; incomplete entries are retried with
    /// backoff instead of sticking as "no data" for the whole session.
    complete: bool,
    attempts: u32,
    retry_at: Option<Instant>,
}

fn retry_lookup<T>(
    mut op: impl FnMut() -> Result<T, crate::client::LcuError>,
) -> Result<T, crate::client::LcuError> {
    match op() {
        Ok(value) => Ok(value),
        Err(_) => {
            std::thread::sleep(Duration::from_millis(120));
            op()
        }
    }
}

/// Fetch one live player's profile, ranked standing and recent matches. Every
/// LCU call is retried once; failed fields keep any data from `previous` and
/// mark the entry incomplete so a later pass retries it.
fn fetch_live_player(
    client: &LcuClient,
    puuid: &str,
    summoner_id: i64,
    champion_id: i64,
    previous: Option<LivePlayerCache>,
    sgp: Option<(&crate::sgp::SgpClient, &'static crate::sgp::SgpServer)>,
) -> LivePlayerCache {
    let started = Instant::now();
    let mut entry = previous.unwrap_or_default();
    if !puuid.is_empty() {
        // Keep the roster puuid even if the profile lookup below fails, so the
        // post-game teammate probe still has someone to ask.
        entry.puuid = puuid.to_owned();
    }
    entry.attempts = entry.attempts.saturating_add(1);
    let mut errors: Vec<String> = Vec::new();

    let summoner = if !puuid.is_empty() {
        retry_lookup(|| client.summoner_by_puuid(puuid))
    } else if summoner_id > 0 {
        retry_lookup(|| client.summoner_by_id(summoner_id))
    } else {
        Err(crate::client::LcuError::InvalidInfo("缺少 puuid / summonerId".into()))
    };
    match summoner {
        Ok(summoner) => {
            entry.puuid = summoner.puuid.clone();
            entry.profile_icon_id = summoner.profile_icon_id;
            entry.level = summoner.summoner_level;
            if !summoner.game_name.trim().is_empty() || !summoner.display_name.trim().is_empty() {
                entry.name = summoner.display();
            }
        }
        Err(error) => errors.push(format!("资料: {error}")),
    }

    let profile_puuid = if !puuid.is_empty() {
        puuid.to_owned()
    } else {
        entry.puuid.trim().to_owned()
    };
    if !profile_puuid.is_empty() {
        match retry_lookup(|| client.ranked_stats_for(&profile_puuid)) {
            Ok(ranked) => entry.ranked = ranked,
            Err(error) => errors.push(format!("段位: {error}")),
        }
        match recent_matches_best(client, &profile_puuid, 10, sgp) {
            Ok(matches) => entry.matches = matches,
            Err(error) => errors.push(format!("近期战绩: {error}")),
        }
    } else {
        errors.push("缺少 PUUID，无法查询战绩".to_owned());
    }

    let succeeded = errors.is_empty();
    // Stop automatic retries after three failed attempts; the page's 刷新
    // button clears this cache and retries from scratch.
    let gave_up = !succeeded && entry.attempts >= 3;
    entry.complete = succeeded || gave_up;
    let elapsed = started.elapsed().as_millis();
    let short_id: String = profile_puuid.chars().take(8).collect();
    let label = if entry.name.is_empty() { "?" } else { entry.name.as_str() };
    if succeeded {
        entry.retry_at = None;
        log::info!(
            "[对局查询] {label} ({short_id}) 段位{}条 战绩{}场 用时{}ms",
            entry.ranked.len(),
            entry.matches.len(),
            elapsed
        );
    } else if gave_up {
        entry.retry_at = None;
        log::warn!(
            "[对局查询] {label} ({short_id}) 连续 {} 次失败，暂停自动重试（点击刷新可重试）：{}",
            entry.attempts,
            errors.join("；")
        );
    } else {
        let backoff = Duration::from_secs(match entry.attempts {
            1 => 3,
            _ => 6,
        });
        entry.retry_at = Some(Instant::now() + backoff);
        log::warn!(
            "[对局查询] {label} ({short_id}) 查询失败（第{}次，{elapsed}ms）：{}；{}秒后重试",
            entry.attempts,
            errors.join("；"),
            backoff.as_secs()
        );
    }

    // Icons are best-effort; failures never mark the data lookup as failed.
    if entry.profile_icon_id > 0 {
        assets::ensure_profile_icon(entry.profile_icon_id, Some(client));
    }
    if champion_id > 0 {
        assets::ensure_champion_icon(champion_id.unsigned_abs() as u32, Some(client));
    }
    let mut top: Vec<(u32, usize)> = Vec::new();
    for m in &entry.matches {
        if m.champion_id == 0 {
            continue;
        }
        match top.iter_mut().find(|(id, _)| *id == m.champion_id) {
            Some((_, count)) => *count += 1,
            None => top.push((m.champion_id, 1)),
        }
    }
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (id, _) in top.into_iter().take(3) {
        assets::ensure_champion_icon(id, Some(client));
    }
    entry
}

/// Recent matches for a live-roster player. SGP is preferred because the local
/// LCU match-history cache for other players is often nearly empty after a game
/// (it can return just 1 game); LCU is the fallback when SGP is unavailable.
fn recent_matches_best(
    client: &LcuClient,
    puuid: &str,
    count: u32,
    sgp: Option<(&crate::sgp::SgpClient, &'static crate::sgp::SgpServer)>,
) -> Result<Vec<MatchSummary>, crate::client::LcuError> {
    if let Some((sgp, server)) = sgp {
        match sgp.match_history(server, puuid, 0, count) {
            Ok(mut history) if !history.matches.is_empty() => {
                for m in &mut history.matches {
                    if let Some(name) = client.champion_name(m.champion_id) {
                        if !name.trim().is_empty() {
                            m.champion = name;
                        }
                    }
                }
                return Ok(history.matches);
            }
            Ok(_) => {}
            Err(error) => log::debug!("[对局查询] SGP 近期战绩读取失败，回退 LCU：{error}"),
        }
    }
    client.recent_matches(puuid, count)
}

/// Fill each visible roster player with profile, ranked standing and recent
/// matches. Lookups run concurrently (a shared 4-worker pool) and failures are
/// retried with backoff instead of being cached as empty forever. Returns true
/// while any visible player still needs a retry, so the service loop can wake
/// sooner than its 20-second idle poll.
fn enrich_live_game(
    client: &LcuClient,
    game: &mut LiveGameInfo,
    cache: &mut HashMap<String, LivePlayerCache>,
    platform: &str,
) -> bool {
    let sgp_server = crate::sgp::server_for_platform(platform);
    let sgp_client = crate::sgp::SgpClient::from_lcu(client).ok();
    let sgp = sgp_client.as_ref().zip(sgp_server);
    let now = Instant::now();
    let mut jobs: Vec<(String, String, i64, i64, Option<LivePlayerCache>)> = Vec::new();
    for player in game.my_team.iter().chain(game.enemy_team.iter()) {
        if player.hidden {
            continue;
        }
        let key = if !player.puuid.trim().is_empty() {
            format!("p:{}", player.puuid.trim())
        } else if player.summoner_id > 0 {
            format!("s:{}", player.summoner_id)
        } else {
            continue;
        };
        let needs_fetch = match cache.get(&key) {
            None => true,
            Some(entry) => !entry.complete && entry.retry_at.is_none_or(|at| now >= at),
        };
        if needs_fetch && !jobs.iter().any(|(queued, ..)| queued == &key) {
            jobs.push((
                key.clone(),
                player.puuid.trim().to_owned(),
                player.summoner_id,
                player.champion_id,
                cache.get(&key).cloned(),
            ));
        }
    }
    if !jobs.is_empty() {
        let total = jobs.len();
        let queue = std::sync::Mutex::new(jobs);
        let results: std::sync::Mutex<Vec<(String, LivePlayerCache)>> = std::sync::Mutex::new(Vec::new());
        let workers = 4_usize.min(total);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let job = queue.lock().ok().and_then(|mut guard| guard.pop());
                    let Some((key, puuid, summoner_id, champion_id, previous)) = job else {
                        break;
                    };
                    let entry = fetch_live_player(client, &puuid, summoner_id, champion_id, previous, sgp);
                    if let Ok(mut guard) = results.lock() {
                        guard.push((key, entry));
                    }
                });
            }
        });
        if let Ok(collected) = results.into_inner() {
            for (key, entry) in collected {
                cache.insert(key, entry);
            }
        }
    }

    let mut pending_retry = false;
    for player in game.my_team.iter_mut().chain(game.enemy_team.iter_mut()) {
        if player.hidden {
            continue;
        }
        let key = if !player.puuid.trim().is_empty() {
            format!("p:{}", player.puuid.trim())
        } else if player.summoner_id > 0 {
            format!("s:{}", player.summoner_id)
        } else {
            continue;
        };
        if let Some(entry) = cache.get(&key) {
            if !entry.complete {
                pending_retry = true;
            }
            if player.name.trim().is_empty() {
                player.name = entry.name.clone();
            }
            if player.puuid.trim().is_empty() && !entry.puuid.trim().is_empty() {
                player.puuid = entry.puuid.clone();
            }
            if player.profile_icon_id <= 0 {
                player.profile_icon_id = entry.profile_icon_id;
            }
            if player.level == 0 {
                player.level = entry.level;
            }
            if player.ranked.is_empty() {
                player.ranked = entry.ranked.clone();
            }
            if player.matches.is_empty() {
                player.matches = entry.matches.clone();
            }
        }
        if player.champion_name.trim().is_empty() && player.champion_id > 0 {
            if let Some(name) = u32::try_from(player.champion_id).ok().and_then(|id| client.champion_name(id)) {
                player.champion_name = name;
            }
        }
        if player.champion_id > 0 {
            assets::ensure_champion_icon(player.champion_id.unsigned_abs() as u32, Some(client));
        }
        // Icons for the compact "常用英雄" row (top three champions of the last 10 games).
        for (champion_id, _, _) in player.top_champions(3) {
            assets::ensure_champion_icon(champion_id, Some(client));
        }
    }
    pending_retry
}

/// Decide the remaining retry budget after one history fetch. Retrying stops
/// early once a new game appears; otherwise each pass consumes one attempt.
fn history_retry_after_fetch(previous_newest: i64, fresh_newest: i64, new_account: bool, retry_left: u32) -> u32 {
    if retry_left == 0 || new_account {
        return 0;
    }
    if fresh_newest > 0 && fresh_newest != previous_newest {
        0
    } else {
        retry_left - 1
    }
}

/// Query the client; refresh the cached match list and rank only when needed
/// (new summoner, a phase transition after a game, manual refresh, a short
/// retry window after a game ends, every 20s while idle, or every 8 ticks).
/// The LCU ignores begIndex/endIndex and caps the list at 30 games, so the UI
/// pages through those 30 client-side.
#[allow(clippy::too_many_arguments)]
fn read_live(
    client: &LcuClient,
    cached_puuid: &mut String,
    cached_matches: &mut Vec<MatchSummary>,
    cached_ranked: &mut Vec<RankedEntry>,
    ticks_since_matches: &mut u32,
    last_phase: &mut String,
    history_retry_left: &mut u32,
    last_matches_id: &mut i64,
    last_history_fetch: &mut Option<std::time::Instant>,
    injected_match: &mut Option<MatchSummary>,
    roster_puuids: &[String],
    platform: &str,
) -> Result<(Summoner, String), String> {
    let summoner = client.current_summoner().map_err(|e| e.to_string())?;
    let platform = if platform.trim().is_empty() {
        client.platform_id().unwrap_or_default()
    } else {
        platform.to_owned()
    };
    let phase = client.gameflow_phase().unwrap_or_else(|_| "None".to_owned());
    let new_account = *cached_puuid != summoner.puuid;
    let phase_changed = phase_needs_history_refresh(last_phase, &phase);
    if *last_phase != phase {
        log::info!(
            "[战绩刷新] 阶段 {} -> {phase}（结束刷新窗口={phase_changed}）",
            if last_phase.is_empty() { "-" } else { last_phase.as_str() }
        );
    }
    *last_phase = phase.clone();
    if new_account {
        *injected_match = None;
    }
    let settling_phase = matches!(phase.as_str(), "WaitingForStats" | "PreEndOfGame" | "EndOfGame");
    let in_game = matches!(
        phase.as_str(),
        "InProgress" | "Reconnect" | "GameStart" | "ChampSelect"
    );
    if phase_changed {
        // The local player's match-history product can lag well behind the end
        // of the game (teammates' lists often update first). Poll every ~2s for
        // up to five minutes; the window closes as soon as a new game appears.
        *history_retry_left = (*history_retry_left).max(150);
        log::info!("[战绩刷新] 对局结束，进入快速刷新（当前最新对局 id={}）", *last_matches_id);
    }

    // Directly surface the just-finished match while the list endpoint lags:
    // 1) ask the end-of-game stats endpoint for its game id;
    // 2) otherwise probe a teammate's fresh match list (theirs updates first),
    //    then fetch the full detail of the new game and build our own row.
    if settling_phase || *history_retry_left > 0 {
        let mut candidate: Option<i64> = None;
        if let Some(game_id) = client.eog_game_id() {
            let known = cached_matches.iter().any(|m| m.game_id == game_id)
                || injected_match.as_ref().is_some_and(|m| m.game_id == game_id);
            if !known {
                candidate = Some(game_id);
            }
        }
        if candidate.is_none() {
            let mut teammate_games: Vec<i64> = Vec::new();
            for puuid in roster_puuids.iter().take(3) {
                if let Ok(list) = client.recent_matches(puuid, 1) {
                    for game_id in list.iter().map(|m| m.game_id) {
                        if game_id > *last_matches_id && !teammate_games.contains(&game_id) {
                            teammate_games.push(game_id);
                        }
                    }
                }
                if !teammate_games.is_empty() {
                    break;
                }
            }
            teammate_games.sort_unstable_by(|a, b| b.cmp(a));
            for game_id in teammate_games.into_iter().take(2) {
                let known = cached_matches.iter().any(|m| m.game_id == game_id)
                    || injected_match.as_ref().is_some_and(|m| m.game_id == game_id);
                if !known {
                    candidate = Some(game_id);
                    break;
                }
            }
        }
        if let Some(game_id) = candidate {
            match client.match_detail(game_id, &summoner.puuid) {
                Ok(detail) => {
                    let contains_self = detail
                        .players
                        .iter()
                        .any(|player| player.puuid.trim() == summoner.puuid.trim());
                    if contains_self {
                        if let Some(summary) = crate::models::summary_from_detail(&detail, &summoner.puuid) {
                            log::info!(
                                "[战绩刷新] 提前取到刚结束的对局 {}：{} {:?} {}",
                                summary.game_id,
                                summary.champion,
                                summary.queue,
                                summary.score_text()
                            );
                            *injected_match = Some(summary);
                        }
                    }
                }
                Err(error) => {
                    log::warn!("[战绩刷新] 读取新对局 {game_id} 详情失败: {error}");
                }
            }
        }
    }

    let timed_due = !in_game && last_history_fetch.is_none_or(|at| at.elapsed() >= Duration::from_secs(20));
    let retry_due = *history_retry_left > 0;
    let manual_due = *ticks_since_matches == 0;
    let should_refresh =
        new_account || phase_changed || manual_due || retry_due || timed_due || *ticks_since_matches >= 8;
    if should_refresh {
        *cached_puuid = summoner.puuid.clone();
        if new_account {
            cached_ranked.clear();
        }
        let started = std::time::Instant::now();
        let sgp_server = crate::sgp::server_for_platform(&platform);
        let sgp_client = if sgp_server.is_some() {
            crate::sgp::SgpClient::from_lcu(client).ok()
        } else {
            None
        };
        let sgp = sgp_client.as_ref().zip(sgp_server);
        match recent_matches_best(client, &summoner.puuid, 30, sgp) {
            Ok(mut fresh) => {
                // Keep the injected row on top until the official list includes
                // it; then drop the synthetic copy.
                if let Some(injected) = injected_match.as_ref() {
                    if fresh.iter().any(|m| m.game_id == injected.game_id) {
                        *injected_match = None;
                    } else {
                        fresh.insert(0, injected.clone());
                    }
                }
                let newest = fresh.first().map(|m| m.game_id).unwrap_or(0);
                let previous_newest = *last_matches_id;
                let changed = *cached_matches != fresh;
                *history_retry_left =
                    history_retry_after_fetch(previous_newest, newest, new_account, *history_retry_left);
                if newest > 0 {
                    *last_matches_id = newest;
                }
                if changed {
                    log::info!(
                        "[战绩刷新] 对局列表已更新：最新 {}（{}），共 {} 场，用时 {}ms",
                        newest,
                        fresh.first().map_or("-", |m| m.champion.as_str()),
                        fresh.len(),
                        started.elapsed().as_millis()
                    );
                }
                *cached_matches = fresh;
            }
            Err(error) => {
                // Keep the previous list instead of wiping it on a hiccup.
                *history_retry_left = history_retry_left.saturating_sub(1);
                log::warn!("[战绩刷新] 读取对局列表失败（保留旧列表）: {error}");
            }
        }
        if let Ok(ranked) = client.current_ranked_stats() {
            if !ranked.is_empty() {
                *cached_ranked = ranked;
            }
        }
        *ticks_since_matches = 0;
        *last_history_fetch = Some(std::time::Instant::now());
    }
    Ok((summoner, phase))
}

/// Icons already present on disk for this summoner and match list.
fn collect_icons(summoner: &Summoner, matches: &[MatchSummary]) -> (Option<PathBuf>, HashMap<u32, PathBuf>) {
    let profile = assets::existing_profile_icon(summoner.profile_icon_id);
    let mut champions = HashMap::new();
    for m in matches {
        if let Some(path) = assets::existing_champion_icon(m.champion_id) {
            champions.insert(m.champion_id, path);
        }
    }
    (profile, champions)
}

/// Try to download/read up to four missing icons per pass. Failed ids back off
/// for 15 passes so an offline machine does not stall every refresh.
fn fetch_missing_icons(
    lcu: Option<&LcuClient>,
    summoner: &Summoner,
    matches: &[MatchSummary],
    tick: u32,
    backoff: &mut HashMap<u32, u32>,
) -> bool {
    const BUDGET: u8 = 4;
    let mut budget = BUDGET;
    let mut fetched = false;

    // Key 0 is reserved for the profile icon (champion ids are always > 0).
    if summoner.profile_icon_id > 0
        && assets::existing_profile_icon(summoner.profile_icon_id).is_none()
        && backoff.get(&0).is_none_or(|&retry| tick >= retry)
    {
        if assets::ensure_profile_icon(summoner.profile_icon_id, lcu).is_some() {
            fetched = true;
        } else {
            backoff.insert(0, tick.wrapping_add(15));
        }
        budget -= 1;
    }

    for m in matches {
        if budget == 0 {
            break;
        }
        if m.champion_id == 0 || assets::existing_champion_icon(m.champion_id).is_some() {
            continue;
        }
        if backoff.get(&m.champion_id).is_some_and(|&retry| tick < retry) {
            continue;
        }
        if assets::ensure_champion_icon(m.champion_id, lcu).is_some() {
            fetched = true;
        } else {
            backoff.insert(m.champion_id, tick.wrapping_add(15));
        }
        budget -= 1;
    }
    fetched
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot() -> Snapshot {
        Snapshot {
            origin: Origin::Demo,
            info: None,
            summoner: mock::demo_summoner(),
            platform_id: String::new(),
            phase: "None".into(),
            matches: mock::demo_matches(),
            note: String::new(),
            ws_connected: false,
            auto_accept: false,
            action_note: String::new(),
            profile_icon: None,
            champion_icons: HashMap::new(),
            champ_select: None,
            champ_live: None,
            live_game: None,
            ready_check: None,
            ranked: mock::demo_ranked(),
        }
    }

    #[test]
    fn aggregates_stats() {
        let s = sample_snapshot();
        assert!(!s.connected());
        assert_eq!(s.matches.len(), 14);
        assert_eq!(s.wins(), 10);
        assert!((s.win_rate() - 10.0 * 100.0 / 14.0).abs() < 0.01);
        assert!(s.avg_kda() > 0.0);
        assert_eq!(s.phase_label(), "空闲");
        assert_eq!(s.ranked.len(), 2);
        assert!(s.live_game.is_none());
    }

    #[test]
    fn game_end_and_settlement_transitions_refresh_history() {
        // Leaving a running game always refreshes, including back to None / Lobby.
        for next in ["WaitingForStats", "PreEndOfGame", "EndOfGame", "None", "Lobby", "ChampSelect"] {
            assert!(phase_needs_history_refresh("InProgress", next), "InProgress -> {next}");
            assert!(phase_needs_history_refresh("Reconnect", next), "Reconnect -> {next}");
        }
        // The settlement chain advances as stats appear, each step refreshes.
        assert!(phase_needs_history_refresh("WaitingForStats", "PreEndOfGame"));
        assert!(phase_needs_history_refresh("WaitingForStats", "EndOfGame"));
        assert!(phase_needs_history_refresh("PreEndOfGame", "EndOfGame"));
        assert!(phase_needs_history_refresh("EndOfGame", "None"));
        assert!(phase_needs_history_refresh("EndOfGame", "Lobby"));
        // Ordinary transitions before a game do not force a history refresh.
        assert!(!phase_needs_history_refresh("Lobby", "Matchmaking"));
        assert!(!phase_needs_history_refresh("ReadyCheck", "ChampSelect"));
        assert!(!phase_needs_history_refresh("ChampSelect", "GameStart"));
        assert!(!phase_needs_history_refresh("", "InProgress"));
        assert!(!phase_needs_history_refresh("InProgress", "InProgress"));
        assert!(!phase_needs_history_refresh("InProgress", "Reconnect"));
    }

    #[test]
    fn history_retry_stops_when_a_new_game_appears() {
        assert_eq!(history_retry_after_fetch(100, 100, false, 5), 4);
        assert_eq!(history_retry_after_fetch(100, 101, false, 5), 0);
        assert_eq!(history_retry_after_fetch(0, 101, true, 5), 0);
        assert_eq!(history_retry_after_fetch(100, 0, false, 1), 0);
        assert_eq!(history_retry_after_fetch(100, 100, false, 0), 0);
    }
}
