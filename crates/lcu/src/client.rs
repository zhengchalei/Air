//! Minimal blocking client for the LCU's loopback HTTPS API.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::discovery::ClientInfo;
use crate::models::{
    AugmentInfo, BenchChampion, ChampSelectInfo, ChampSelectLive, ChampSelectSlot, ChampionChoice, ClaimOption,
    ClaimOutcome, ClaimOverview, ClaimableReward, HonorBallot, LiveGameInfo, LivePlayer, MatchDetail, MatchSummary,
    RankedEntry,
    ReadyCheckInfo, ReplayMetadata, SkinOption, Summoner, Teammate, parse_match_detail, parse_matches, parse_ranked_stats, queue_label,
};

#[derive(Debug, thiserror::Error)]
pub enum LcuError {
    #[error("HTTP 请求失败: {0}")]
    Http(#[from] reqwest::Error),
    #[error("LCU 返回 {status}: {body}")]
    Status { status: u16, body: String },
    #[error("无法解析 LCU 响应: {0}")]
    Json(#[from] serde_json::Error),
    #[error("LCU 返回了空响应")]
    Empty,
    #[error("客户端信息无效: {0}")]
    InvalidInfo(String),
}

/// Blocking LCU client. Create it on a worker thread, never on the UI thread.
pub struct LcuClient {
    info: ClientInfo,
    http: reqwest::blocking::Client,
}

impl LcuClient {
    pub fn new(info: ClientInfo) -> Result<Self, LcuError> {
        if info.port == 0 || info.token.trim().is_empty() {
            return Err(LcuError::InvalidInfo("端口或令牌为空".into()));
        }
        let http = reqwest::blocking::Client::builder()
            // The client serves a self-signed certificate on loopback.
            .danger_accept_invalid_certs(true)
            // Never route 127.0.0.1 through a system proxy.
            .no_proxy()
            .connect_timeout(Duration::from_millis(1_200))
            .timeout(Duration::from_millis(2_500))
            .build()?;
        Ok(Self { info, http })
    }

    pub fn info(&self) -> &ClientInfo {
        &self.info
    }

    fn get_text(&self, path: &str) -> Result<String, LcuError> {
        let url = format!("https://127.0.0.1:{}{}", self.info.port, path);
        let response = self
            .http
            .get(&url)
            .basic_auth("riot", Some(&self.info.token))
            .header(reqwest::header::ACCEPT, "application/json")
            .send()?;
        let status = response.status();
        let body = response.text()?;
        if !status.is_success() {
            let snippet: String = body.chars().take(160).collect();
            return Err(LcuError::Status { status: status.as_u16(), body: snippet });
        }
        if body.trim().is_empty() {
            return Err(LcuError::Empty);
        }
        Ok(body)
    }

    fn get_json<T: DeserializeOwned>(&self, path: &str) -> Result<T, LcuError> {
        Ok(serde_json::from_str(&self.get_text(path)?)?)
    }

    fn get_bytes(&self, path: &str) -> Result<Vec<u8>, LcuError> {
        let url = format!("https://127.0.0.1:{}{}", self.info.port, path);
        let response = self
            .http
            .get(&url)
            .basic_auth("riot", Some(&self.info.token))
            .send()?;
        let status = response.status();
        let bytes = response.bytes()?;
        if !status.is_success() {
            let snippet: String = String::from_utf8_lossy(&bytes).chars().take(160).collect();
            return Err(LcuError::Status { status: status.as_u16(), body: snippet });
        }
        if bytes.is_empty() {
            return Err(LcuError::Empty);
        }
        Ok(bytes.to_vec())
    }

    /// PATCH with a JSON body; used by champion-select actions such as skins.
    fn patch_json<B: serde::Serialize>(&self, path: &str, body: &B) -> Result<(), LcuError> {
        let url = format!("https://127.0.0.1:{}{}", self.info.port, path);
        let response = self
            .http
            .patch(&url)
            .basic_auth("riot", Some(&self.info.token))
            .header(reqwest::header::ACCEPT, "application/json")
            .json(body)
            .send()?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let body = response.text().unwrap_or_default();
        let snippet: String = body.chars().take(160).collect();
        Err(LcuError::Status { status: status.as_u16(), body: snippet })
    }

    /// PUT with a JSON body; used by mission reward claims.
    fn put_json<B: serde::Serialize>(&self, path: &str, body: &B) -> Result<(), LcuError> {
        let url = format!("https://127.0.0.1:{}{}", self.info.port, path);
        let response = self
            .http
            .put(&url)
            .basic_auth("riot", Some(&self.info.token))
            .header(reqwest::header::ACCEPT, "application/json")
            .json(body)
            .send()?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let body = response.text().unwrap_or_default();
        let snippet: String = body.chars().take(160).collect();
        Err(LcuError::Status { status: status.as_u16(), body: snippet })
    }

    /// POST a JSON body and expect an empty / success response.
    fn post_json<B: serde::Serialize>(&self, path: &str, body: &B) -> Result<(), LcuError> {
        let url = format!("https://127.0.0.1:{}{}", self.info.port, path);
        let response = self
            .http
            .post(&url)
            .basic_auth("riot", Some(&self.info.token))
            .header(reqwest::header::ACCEPT, "application/json")
            .json(body)
            .send()?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let body = response.text().unwrap_or_default();
        let snippet: String = body.chars().take(160).collect();
        Err(LcuError::Status { status: status.as_u16(), body: snippet })
    }

    /// DELETE with an empty body (leaving a lobby).
    fn delete_empty(&self, path: &str) -> Result<(), LcuError> {
        let url = format!("https://127.0.0.1:{}{}", self.info.port, path);
        let response = self
            .http
            .delete(&url)
            .basic_auth("riot", Some(&self.info.token))
            .header(reqwest::header::ACCEPT, "application/json")
            .send()?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let body = response.text().unwrap_or_default();
        let snippet: String = body.chars().take(160).collect();
        Err(LcuError::Status { status: status.as_u16(), body: snippet })
    }

    /// POST with an empty body; used by actions such as accepting a ready check.
    fn post_empty(&self, path: &str) -> Result<(), LcuError> {
        let url = format!("https://127.0.0.1:{}{}", self.info.port, path);
        let response = self
            .http
            .post(&url)
            .basic_auth("riot", Some(&self.info.token))
            .header(reqwest::header::CONTENT_LENGTH, "0")
            .send()?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let body = response.text().unwrap_or_default();
        let snippet: String = body.chars().take(160).collect();
        Err(LcuError::Status { status: status.as_u16(), body: snippet })
    }

    /// `GET /lol-summoner/v1/current-summoner`. Fails while not logged in.
    pub fn current_summoner(&self) -> Result<Summoner, LcuError> {
        self.get_json("/lol-summoner/v1/current-summoner")
    }

    /// `GET /lol-gameflow/v1/gameflow-phase` → "Lobby", "ChampSelect", "InProgress"…
    pub fn gameflow_phase(&self) -> Result<String, LcuError> {
        self.get_json("/lol-gameflow/v1/gameflow-phase")
    }

    /// Localized champion title (e.g. 铸星龙王 for 136) from the client's own
    /// data bundle. Tencent match-history payloads omit `championName`, so names
    /// arrive as `英雄 {id}` until resolved here. The summary is cached for the
    /// lifetime of the process (262 entries, one request).
    fn localized_champion_name(&self, champion_id: u32) -> Option<String> {
        self.champion_names().get(&champion_id).cloned()
    }

    /// Localized champion names for every id, fetched once per process.
    pub fn champion_names(&self) -> Arc<HashMap<u32, String>> {
        static CACHE: OnceLock<Mutex<Option<Arc<HashMap<u32, String>>>>> = OnceLock::new();
        let Some(mut guard) = CACHE.get_or_init(|| Mutex::new(None)).lock().ok() else {
            return Arc::new(HashMap::new());
        };
        if guard.is_none() {
            let entries: Vec<ChampionSummaryEntry> = self
                .get_json("/lol-game-data/assets/v1/champion-summary.json")
                .unwrap_or_default();
            *guard = Some(Arc::new(build_champion_map(entries)));
        }
        guard.clone().unwrap_or_else(|| Arc::new(HashMap::new()))
    }

    /// Riot internal champion aliases (e.g. 147 → "Seraphine") used to query
    /// external static-data catalogs. Cached for the lifetime of the process.
    pub fn champion_aliases(&self) -> HashMap<u32, String> {
        static CACHE: OnceLock<Mutex<Option<HashMap<u32, String>>>> = OnceLock::new();
        let Ok(mut guard) = CACHE.get_or_init(|| Mutex::new(None)).lock() else {
            return HashMap::new();
        };
        if guard.is_none() {
            let entries: Vec<ChampionSummaryEntry> =
                self.get_json("/lol-game-data/assets/v1/champion-summary.json").unwrap_or_default();
            let map = entries
                .into_iter()
                .filter(|entry| entry.id > 0 && !entry.alias.trim().is_empty())
                .filter_map(|entry| u32::try_from(entry.id).ok().map(|id| (id, entry.alias.trim().to_owned())))
                .collect();
            *guard = Some(map);
        }
        guard.clone().unwrap_or_default()
    }

    /// Replace the `英雄 {id}` placeholder with the localized champion title.
    fn resolve_champion(&self, champion_id: u32, champion: &mut String) {
        if !is_generic_champion(champion_id, champion) {
            return;
        }
        if let Some(name) = self.localized_champion_name(champion_id) {
            *champion = name;
        }
    }

    /// Recent finished games for `puuid` (`begIndex=0&endIndex=count-1`).
    pub fn recent_matches(&self, puuid: &str, count: u32) -> Result<Vec<MatchSummary>, LcuError> {
        let end = count.saturating_sub(1);
        self.recent_matches_range(puuid, 0, end)
    }

    /// Finished games for `puuid` in the inclusive index range `beg_index..=end_index`.
    pub fn recent_matches_range(&self, puuid: &str, beg_index: u32, end_index: u32) -> Result<Vec<MatchSummary>, LcuError> {
        if puuid.trim().is_empty() {
            return Ok(Vec::new());
        }
        let body = self.get_text(&format!(
            "/lol-match-history/v1/products/lol/{puuid}/matches?begIndex={beg_index}&endIndex={end_index}"
        ))?;
        let mut matches = parse_matches(&body, puuid)?;
        for m in &mut matches {
            self.resolve_champion(m.champion_id, &mut m.champion);
        }
        Ok(matches)
    }

    /// Full scoreboard for one game: GET /lol-match-history/v1/games/{gameId}.
    /// 海克斯大乱斗 augments are resolved against the local catalog when present.
    pub fn match_detail(&self, game_id: i64, puuid: &str) -> Result<MatchDetail, LcuError> {
        let body = self.get_text(&format!("/lol-match-history/v1/games/{game_id}"))?;
        let mut detail = parse_match_detail(&body, puuid)?;
        for player in &mut detail.players {
            self.resolve_champion(player.champion_id, &mut player.champion);
        }
        let mut used: Vec<u32> = Vec::new();
        for player in &detail.players {
            for id in &player.augments {
                if !used.contains(id) {
                    used.push(*id);
                }
            }
        }
        if !used.is_empty() {
            if let Ok(catalog) = self.augment_catalog() {
                for id in used {
                    if let Some(info) = catalog.get(&id) {
                        detail.augment_catalog.insert(id, info.clone());
                    }
                }
            }
        }
        Ok(detail)
    }

    /// Local 海克斯大乱斗 augment catalog:
    /// GET /lol-game-data/assets/v1/cherry-augments.json (cached in-process).
    pub fn augment_catalog(&self) -> Result<HashMap<u32, AugmentInfo>, LcuError> {
        static CACHE: OnceLock<Mutex<Option<HashMap<u32, AugmentInfo>>>> = OnceLock::new();
        let mut guard = CACHE
            .get_or_init(|| Mutex::new(None))
            .lock()
            .map_err(|_| LcuError::InvalidInfo("海克斯目录缓存锁失败".into()))?;
        if let Some(map) = guard.as_ref() {
            return Ok(map.clone());
        }
        let body = self.get_text("/lol-game-data/assets/v1/cherry-augments.json")?;
        let map = parse_augment_catalog(&body)?;
        *guard = Some(map.clone());
        Ok(map)
    }

    /// Current-season solo and flex standing:
    /// GET /lol-ranked/v1/current-ranked-stats → the two queue entries (unranked when absent).
    pub fn current_ranked_stats(&self) -> Result<Vec<RankedEntry>, LcuError> {
        let body = self.get_text("/lol-ranked/v1/current-ranked-stats")?;
        Ok(parse_ranked_stats(&body)?)
    }

    /// Profile of any summoner on the current server:
    /// GET /lol-summoner/v2/summoners/puuid/{puuid}. Fails with 404 for other servers.
    pub fn summoner_by_puuid(&self, puuid: &str) -> Result<Summoner, LcuError> {
        let puuid = puuid.trim();
        if puuid.is_empty() {
            return Err(LcuError::InvalidInfo("puuid 为空".into()));
        }
        self.get_json(&format!("/lol-summoner/v2/summoners/puuid/{puuid}"))
    }

    /// Profile of a summoner by numeric id:
    /// GET /lol-summoner/v1/summoners/{summonerId} (used when only a cell's summonerId is known).
    pub fn summoner_by_id(&self, summoner_id: i64) -> Result<Summoner, LcuError> {
        if summoner_id <= 0 {
            return Err(LcuError::InvalidInfo("召唤师 ID 无效".into()));
        }
        self.get_json(&format!("/lol-summoner/v1/summoners/{summoner_id}"))
    }

    /// Post-game honor ballot: GET /lol-honor-v2/v1/ballot/.
    pub fn honor_ballot(&self) -> Result<HonorBallot, LcuError> {
        self.get_json("/lol-honor-v2/v1/ballot/")
    }

    /// Give one honor vote (HEART) to a teammate: POST /lol-honor/v1/honor.
    pub fn honor_player(&self, puuid: &str) -> Result<(), LcuError> {
        let body = serde_json::json!({
            "honorType": "HEART",
            "recipientPuuid": puuid.trim(),
        });
        self.post_json("/lol-honor/v1/honor", &body)
    }

    /// Submit / finish the honor ballot: POST /lol-honor/v1/ballot.
    pub fn complete_honor_ballot(&self) -> Result<(), LcuError> {
        self.post_empty("/lol-honor/v1/ballot")
    }

    /// Resolve an exact Riot ID through the LCU:
    /// GET /lol-summoner/v1/alias/lookup?gameName=…&tagLine=…
    /// Returns None when Riot does not know that name#tag pair, and the PUUID
    /// otherwise (even when the account lives on another region).
    pub fn alias_lookup_exact(&self, game_name: &str, tag_line: &str) -> Result<Option<String>, LcuError> {
        let name = crate::rc::encode_query(game_name.trim());
        let tag = crate::rc::encode_query(tag_line.trim());
        let value: serde_json::Value =
            self.get_json(&format!("/lol-summoner/v1/alias/lookup?gameName={name}&tagLine={tag}"))?;
        let puuid = value.get("puuid").and_then(|v| v.as_str()).unwrap_or("").trim().to_owned();
        Ok((!puuid.is_empty()).then_some(puuid))
    }

    /// Game id of the just-finished match from the end-of-game stats endpoint.
    /// Only available while the client is in the WaitingForStats /
    /// PreEndOfGame / EndOfGame phases; used to surface the new match before
    /// the (often lagging) match-history list includes it.
    pub fn eog_game_id(&self) -> Option<i64> {
        fn find(value: &serde_json::Value) -> Option<i64> {
            let obj = value.as_object()?;
            if let Some(id) = obj.get("gameId").and_then(serde_json::Value::as_i64).filter(|id| *id > 0) {
                return Some(id);
            }
            for key in ["eogStatsBlock", "statsBlock", "stats", "game"] {
                if let Some(found) = obj.get(key).and_then(find) {
                    return Some(found);
                }
            }
            None
        }
        for path in ["/lol-end-of-game/v1/eog-stats-block", "/lol-end-of-game/v1/gameclient-eog-stats-block"] {
            let Ok(body) = self.get_text(path) else {
                continue;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&body) else {
                continue;
            };
            if let Some(id) = find(&value) {
                return Some(id);
            }
        }
        None
    }

    /// Solo and flex standing of any summoner:
    /// GET /lol-ranked/v1/ranked-stats/{puuid} → the two queue entries (unranked when absent).
    pub fn ranked_stats_for(&self, puuid: &str) -> Result<Vec<RankedEntry>, LcuError> {
        let puuid = puuid.trim();
        if puuid.is_empty() {
            return Err(LcuError::InvalidInfo("puuid 为空".into()));
        }
        let body = self.get_text(&format!("/lol-ranked/v1/ranked-stats/{puuid}"))?;
        Ok(parse_ranked_stats(&body)?)
    }

    /// Current shard/platform id from the chat profile (e.g. `NJ100`).
    pub fn platform_id(&self) -> Result<String, LcuError> {
        let value: serde_json::Value = self.get_json("/lol-chat/v1/me")?;
        Ok(value
            .get("platformId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_owned())
    }

    /// Entitlements access token used for SGP match-history queries.
    pub fn entitlements_token(&self) -> Result<String, LcuError> {
        let value: serde_json::Value = self.get_json("/entitlements/v1/token")?;
        let token = value
            .get("accessToken")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_owned();
        if token.is_empty() {
            return Err(LcuError::InvalidInfo("未获取到访问令牌".into()));
        }
        Ok(token)
    }

    /// League-session token used for SGP summoner-ledge / ranked queries.
    pub fn league_session_token(&self) -> Result<String, LcuError> {
        let value: serde_json::Value = self.get_json("/lol-league-session/v1/league-session-token")?;
        let token = value.as_str().unwrap_or("").trim().to_owned();
        if token.is_empty() {
            return Err(LcuError::InvalidInfo("未获取到会话令牌".into()));
        }
        Ok(token)
    }

    /// Item catalog from the client's asset bundle (id → icon path).
    pub fn items_index(&self) -> Result<Vec<IconIndexEntry>, LcuError> {
        self.get_json("/lol-game-data/assets/v1/items.json")
    }

    /// Summoner spell catalog from the client's asset bundle (id → icon path).
    pub fn summoner_spells_index(&self) -> Result<Vec<IconIndexEntry>, LcuError> {
        self.get_json("/lol-game-data/assets/v1/summoner-spells.json")
    }

    /// Any PNG/JPEG exposed under /lol-game-data/assets/… (item and spell icons).
    pub fn game_asset(&self, path: &str) -> Result<Vec<u8>, LcuError> {
        if !path.starts_with("/lol-game-data/assets/") {
            return Err(LcuError::InvalidInfo(format!("非法资源路径: {path}")));
        }
        self.get_bytes(path)
    }

    /// Minute-by-minute match timeline: GET /lol-match-history/v1/game-timelines/{gameId}.
    pub fn match_timeline(&self, game_id: i64) -> Result<crate::timeline::MatchTimeline, LcuError> {
        let body = self.get_text(&format!("/lol-match-history/v1/game-timelines/{game_id}"))?;
        Ok(crate::timeline::parse_timeline(&body)?)
    }

    /// Client replay state for one match: GET /lol-replays/v1/metadata/{gameId}.
    pub fn replay_metadata(&self, game_id: i64) -> Result<ReplayMetadata, LcuError> {
        self.get_json(&format!("/lol-replays/v1/metadata/{game_id}"))
    }

    /// Ask the client to download the .rofl file for one match.
    pub fn download_replay(&self, game_id: i64) -> Result<(), LcuError> {
        self.post_json(
            &format!("/lol-replays/v1/rofls/{game_id}/download"),
            &serde_json::json!({ "componentType": "replay-button_match-history" }),
        )
    }

    /// Open the client replay viewer for an already downloaded match.
    pub fn watch_replay(&self, game_id: i64) -> Result<(), LcuError> {
        self.post_json(
            &format!("/lol-replays/v1/rofls/{game_id}/watch"),
            &serde_json::json!({ "componentType": "replay-button_match-history" }),
        )
    }

    /// Create a custom game lobby using the same payload as the League
    /// client's own custom-game screen: POST /lol-lobby/v2/lobby.
    ///
    /// The payload must carry the top-level `queueId` and the extra
    /// configuration fields (`spectatorDelayEnabled`, `hidePublicly`,
    /// `aramMapMutator`); without them the client answers INVALID_LOBBY.
    /// Tencent's custom 海克斯大乱斗 is queue 3270 / gameMode KIWI / map 12.
    pub fn create_custom_lobby(
        &self,
        queue_id: i64,
        game_mode: &str,
        map_id: i64,
        lobby_name: &str,
    ) -> Result<(), LcuError> {
        let body = custom_lobby_body(queue_id, game_mode, map_id, lobby_name);
        self.post_json("/lol-lobby/v2/lobby", &body)
    }

    /// Leave the current lobby / party: DELETE /lol-lobby/v2/lobby.
    pub fn leave_lobby(&self) -> Result<(), LcuError> {
        self.delete_empty("/lol-lobby/v2/lobby")
    }

    /// Start champion select inside the current custom game lobby:
    /// POST /lol-lobby/v1/lobby/custom/start-champ-select.
    pub fn start_custom_champ_select(&self) -> Result<(), LcuError> {
        self.post_json(
            "/lol-lobby/v1/lobby/custom/start-champ-select",
            &serde_json::json!({ "freeChampions": true }),
        )
    }

    /// Accept the ready check: POST /lol-matchmaking/v1/ready-check/accept.
    pub fn accept_ready_check(&self) -> Result<(), LcuError> {
        self.post_empty("/lol-matchmaking/v1/ready-check/accept")
    }

    /// Decline the ready check: POST /lol-matchmaking/v1/ready-check/decline.
    pub fn decline_ready_check(&self) -> Result<(), LcuError> {
        self.post_empty("/lol-matchmaking/v1/ready-check/decline")
    }

    /// Ready-check panel state: GET /lol-matchmaking/v1/ready-check.
    pub fn ready_check(&self) -> Result<ReadyCheckInfo, LcuError> {
        let body = self.get_text("/lol-matchmaking/v1/ready-check")?;
        Ok(parse_ready_check(&body)?)
    }

    /// Localized champion name without needing a match payload.
    pub fn champion_name(&self, champion_id: u32) -> Option<String> {
        self.localized_champion_name(champion_id)
    }

    /// Swap to a champion on the bench (ARAM / bench modes):
    /// POST /lol-champ-select/v1/session/bench/swap/{championId}.
    pub fn bench_swap(&self, champion_id: i64) -> Result<(), LcuError> {
        if champion_id <= 0 {
            return Err(LcuError::InvalidInfo("英雄 ID 无效".into()));
        }
        self.post_empty(&format!("/lol-champ-select/v1/session/bench/swap/{champion_id}"))
    }

    /// Reroll the current champion: POST /lol-champ-select/v1/session/my-selection/reroll.
    pub fn reroll(&self) -> Result<(), LcuError> {
        self.post_empty("/lol-champ-select/v1/session/my-selection/reroll")
    }

    /// Pick (and lock in) a champion for my active pick action:
    /// PATCH /lol-champ-select/v1/session/actions/{actionId}
    /// { championId, completed: true, type: "pick" }.
    pub fn pick_champion(&self, action_id: i64, champion_id: i64) -> Result<(), LcuError> {
        if action_id <= 0 || champion_id <= 0 {
            return Err(LcuError::InvalidInfo("选择动作或英雄 ID 无效".into()));
        }
        self.patch_json(
            &format!("/lol-champ-select/v1/session/actions/{action_id}"),
            &serde_json::json!({ "championId": champion_id, "completed": true, "type": "pick" }),
        )
    }

    /// Pick a skin during champion select:
    /// PATCH /lol-champ-select/v1/session/my-selection { selectedSkinId }.
    pub fn select_skin(&self, skin_id: i64) -> Result<(), LcuError> {
        if skin_id <= 0 {
            return Err(LcuError::InvalidInfo("皮肤 ID 无效".into()));
        }
        self.patch_json("/lol-champ-select/v1/session/my-selection", &serde_json::json!({ "selectedSkinId": skin_id }))
    }

    /// Square champion icon from the client's own asset bundle (no internet needed).
    pub fn champion_icon(&self, champion_id: u32) -> Result<Vec<u8>, LcuError> {
        self.get_bytes(&format!("/lol-game-data/assets/v1/champion-icons/{champion_id}.png"))
    }

    /// Profile icon from the client's own asset bundle.
    pub fn profile_icon(&self, icon_id: i64) -> Result<Vec<u8>, LcuError> {
        self.get_bytes(&format!("/lol-game-data/assets/v1/profile-icons/{icon_id}.jpg"))
    }

    /// Read-only champion-select helper: my team plus each player's last five games.
    ///
    /// Fails when no champion-select session is active (the LCU answers 404).
    pub fn champ_select_info(&self) -> Result<ChampSelectInfo, LcuError> {
        let session: ChampSelectSession = self.get_json("/lol-champ-select/v1/session")?;
        let mut teammates = Vec::with_capacity(session.my_team.len());
        for member in &session.my_team {
            let summoner: Option<Summoner> = if member.summoner_id > 0 {
                self.get_json(&format!("/lol-summoner/v1/summoners/{}", member.summoner_id)).ok()
            } else {
                None
            };
            let summoner = summoner.unwrap_or_default();
            let name = if !summoner.game_name.trim().is_empty() {
                summoner.display()
            } else if !summoner.display_name.trim().is_empty() {
                summoner.display_name.clone()
            } else {
                format!("玩家 {}", member.summoner_id)
            };
            let matches = if summoner.puuid.trim().is_empty() {
                Vec::new()
            } else {
                self.recent_matches(&summoner.puuid, 5).unwrap_or_default()
            };
            let member_puuid = if !member.puuid.trim().is_empty() {
                member.puuid.trim().to_owned()
            } else {
                summoner.puuid.clone()
            };
            teammates.push(Teammate {
                cell_id: member.cell_id,
                puuid: member_puuid,
                name,
                is_self: member.cell_id == session.local_player_cell_id,
                position: position_label(&member.assigned_position),
                champion_id: member.champion_id,
                matches,
            });
        }
        // Put the local player first, keep LCU order for everybody else.
        teammates.sort_by_key(|t| !t.is_self);
        Ok(ChampSelectInfo { teammates })
    }

    /// Lightweight live champion-select state for the side mini window: my
    /// champion, bench champions, reroll budget, timer phase and unlocked skins.
    ///
    /// Fails when no champion-select session is active (the LCU answers 404).
    pub fn champ_select_live(&self) -> Result<ChampSelectLive, LcuError> {
        let session: ChampSelectSession = self.get_json("/lol-champ-select/v1/session")?;
        let mut my_team: Vec<ChampSelectSlot> = session
            .my_team
            .iter()
            .map(|member| ChampSelectSlot {
                cell_id: member.cell_id,
                summoner_id: member.summoner_id,
                puuid: member.puuid.trim().to_owned(),
                champion_id: member.champion_id,
                selected_skin_id: member.selected_skin_id,
                position: position_label(&member.assigned_position),
                is_self: member.cell_id == session.local_player_cell_id,
            })
            .collect();
        my_team.sort_by_key(|slot| !slot.is_self);
        let me = my_team.iter().find(|slot| slot.is_self);
        let current_champion_id = me.map_or(0, |slot| slot.champion_id);
        let current_champion_name = u32::try_from(current_champion_id)
            .ok()
            .filter(|id| *id > 0)
            .and_then(|id| self.localized_champion_name(id))
            .unwrap_or_else(|| if current_champion_id > 0 { format!("英雄 {current_champion_id}") } else { String::new() });

        let selector: RawSkinSelectorInfo =
            self.get_json("/lol-champ-select/v1/skin-selector-info").unwrap_or_default();
        let pickable_champion_ids: Vec<i64> =
            self.get_json("/lol-champ-select/v1/pickable-champion-ids").unwrap_or_default();

        let mut skins = Vec::new();
        if current_champion_id > 0 && session.allow_skin_selection && !selector.skin_selection_disabled && !session.is_spectating {
            if let Ok(body) = self.get_text("/lol-champ-select/v1/skin-carousel-skins") {
                skins = parse_carousel_skins(&body).unwrap_or_default();
            }
        }
        let selected_skin_id = if selector.selected_skin_id > 0 {
            selector.selected_skin_id
        } else {
            me.map_or(0, |slot| slot.selected_skin_id)
        };

        // 海克斯大乱斗 / 极地大乱斗的“选择你的英雄”阶段（选用阶段）里，客户端
        // 提供的候选英雄来自 subset-champion-list，而不是 benchChampions；
        // 玩家选人需要完成自己尚未完成的 pick 动作。
        let pick_action = session
            .actions
            .iter()
            .flatten()
            .filter(|action| {
                action.action_type == "pick"
                    && action.actor_cell_id == session.local_player_cell_id
                    && !action.completed
            })
            .min_by_key(|action| u8::from(!action.is_in_progress));
        let pick_action_id = pick_action.map_or(0, |action| action.action_id);
        let mut subset_champions: Vec<ChampionChoice> = Vec::new();
        if current_champion_id <= 0 && session.timer.phase == "BAN_PICK" && pick_action_id > 0 {
            let subset_ids: Vec<i64> = self
                .get_json("/lol-lobby-team-builder/champ-select/v1/subset-champion-list")
                .or_else(|_| self.get_json("/lol-champ-select/v1/subset-champion-list"))
                .unwrap_or_default();
            for id in subset_ids.into_iter().filter(|id| *id > 0) {
                let name = u32::try_from(id)
                    .ok()
                    .and_then(|champion| self.localized_champion_name(champion))
                    .unwrap_or_else(|| format!("英雄 {id}"));
                subset_champions.push(ChampionChoice { champion_id: id, name });
            }
        }

        Ok(ChampSelectLive {
            local_cell_id: session.local_player_cell_id,
            my_team,
            current_champion_id,
            current_champion_name,
            bench: session
                .bench_champions
                .iter()
                .filter(|bench| bench.champion_id > 0)
                .map(|bench| BenchChampion { champion_id: bench.champion_id, is_priority: bench.is_priority })
                .collect(),
            bench_enabled: session.bench_enabled,
            allow_subset_champion_picks: session.allow_subset_champion_picks,
            allow_rerolling: session.allow_rerolling,
            rerolls_remaining: session.rerolls_remaining,
            timer_phase: session.timer.phase.clone(),
            is_spectating: session.is_spectating,
            allow_skin_selection: session.allow_skin_selection,
            selected_skin_id,
            skins,
            subset_champions,
            pick_action_id,
            pickable_champion_ids,
        })
    }
    /// Roster of the current match context, chosen from the LCU phase:
    /// * Lobby / Matchmaking / ReadyCheck → `GET /lol-lobby/v2/lobby` members
    /// * ChampSelect → `/lol-champ-select/v1/session` myTeam + theirTeam
    /// * InProgress / Reconnect / GameStart → `/lol-gameflow/v1/session` gameData teams
    ///
    /// Only ids, names and picks come from this call; the service fills in each
    /// player's profile, ranked standing and recent matches from its own cache.
    pub fn live_roster(&self, phase: &str, self_puuid: &str) -> Result<LiveGameInfo, LcuError> {
        let mut game = match phase {
            "Lobby" | "Matchmaking" | "ReadyCheck" => {
                let body = self.get_text("/lol-lobby/v2/lobby")?;
                parse_lobby_roster(&body, self_puuid)?
            }
            "ChampSelect" => {
                let body = self.get_text("/lol-champ-select/v1/session")?;
                let mut game = parse_champ_select_roster(&body, self_puuid)?;
                if let Ok(session) = self.get_text("/lol-gameflow/v1/session") {
                    if let Ok(flow) = parse_gameflow_roster(&session, self_puuid) {
                        if !flow.queue.is_empty() {
                            game.queue = flow.queue;
                        }
                        if !flow.game_mode.is_empty() {
                            game.game_mode = flow.game_mode;
                        }
                    }
                }
                game
            }
            "InProgress" | "Reconnect" | "GameStart" => {
                let body = self.get_text("/lol-gameflow/v1/session")?;
                parse_gameflow_roster(&body, self_puuid)?
            }
            _ => return Err(LcuError::InvalidInfo(format!("当前阶段无对局信息: {phase}"))),
        };
        // Localized champion names for every visible pick.
        let mut ids: Vec<i64> = Vec::new();
        for player in game.my_team.iter().chain(game.enemy_team.iter()) {
            if player.champion_id > 0 && !ids.contains(&player.champion_id) {
                ids.push(player.champion_id);
            }
        }
        for id in ids {
            if let Some(name) = u32::try_from(id).ok().and_then(|champion| self.localized_champion_name(champion)) {
                for player in game.my_team.iter_mut().chain(game.enemy_team.iter_mut()) {
                    if player.champion_id == id {
                        player.champion_name = name.clone();
                    }
                }
            }
        }
        Ok(game)
    }
    /// Everything claimable right now: event hub / pass unclaimed rewards,
    /// missions waiting for a reward choice, and reward grants pending selection.
    pub fn claim_overview(&self) -> Result<ClaimOverview, LcuError> {
        let mut items: Vec<ClaimableReward> = Vec::new();
        let mut any_ok = false;
        let mut last_error: Option<LcuError> = None;

        match self
            .get_text("/lol-rewards/v1/grants?status=PENDING_SELECTION")
            .and_then(|body| parse_claim_grants(&body).map_err(LcuError::from))
        {
            Ok(mut grants) => {
                any_ok = true;
                items.append(&mut grants);
            }
            Err(error) => last_error = Some(error),
        }
        match self
            .get_text("/lol-missions/v1/missions")
            .and_then(|body| parse_claim_missions(&body).map_err(LcuError::from))
        {
            Ok(mut missions) => {
                any_ok = true;
                items.append(&mut missions);
            }
            Err(error) => last_error = Some(error),
        }
        match self
            .get_text("/lol-event-hub/v1/events")
            .and_then(|body| parse_claim_events(&body).map_err(LcuError::from))
        {
            Ok(events) => {
                any_ok = true;
                for mut event in events {
                    let mut options: Vec<ClaimOption> = Vec::new();
                    for suffix in ["reward-track/items", "reward-track/bonus-items"] {
                        let path = format!("/lol-event-hub/v1/events/{}/{suffix}", event.id);
                        if let Ok(body) = self.get_text(&path) {
                            if let Ok(mut parsed) = parse_claim_event_options(&body) {
                                options.append(&mut parsed);
                            }
                        }
                    }
                    // Drop duplicate reward groups (items and bonus items may overlap).
                    let mut seen: Vec<String> = Vec::new();
                    options.retain(|option| {
                        if option.key.is_empty() {
                            return true;
                        }
                        if seen.contains(&option.key) {
                            false
                        } else {
                            seen.push(option.key.clone());
                            true
                        }
                    });
                    event.max_selections = options.len() as u32;
                    event.options = options;
                    items.push(event);
                }
            }
            Err(error) => last_error = Some(error),
        }
        if !any_ok {
            return Err(last_error.unwrap_or(LcuError::Empty));
        }
        let rank = |kind: &str| match kind {
            "event" => 0,
            "mission" => 1,
            "grant" => 2,
            _ => 3,
        };
        items.sort_by_key(|item| rank(&item.kind));
        Ok(ClaimOverview { items })
    }

    /// Claim one overview item (grant selection, mission reward group, event hub claim-all).
    pub fn claim_reward(&self, item: &ClaimableReward) -> Result<(), LcuError> {
        self.claim_reward_with_keys(item, None)
    }

    /// Claim one overview item using explicit user-chosen option keys when provided,
    /// falling back to `item.chosen_options()` otherwise.
    pub fn claim_reward_with_keys(&self, item: &ClaimableReward, custom_keys: Option<&[String]>) -> Result<(), LcuError> {
        let resolve_keys = || -> Vec<String> {
            if let Some(keys) = custom_keys {
                let limit = usize::try_from(item.max_selections.max(1)).unwrap_or(usize::MAX);
                let filtered: Vec<String> = keys
                    .iter()
                    .filter(|key| item.options.iter().any(|opt| &opt.key == *key))
                    .take(limit)
                    .cloned()
                    .collect();
                if !filtered.is_empty() {
                    return filtered;
                }
            }
            item.chosen_options().into_iter().map(|option| option.key.clone()).collect()
        };
        match item.kind.as_str() {
            "grant" => {
                let selections = resolve_keys();
                if selections.is_empty() {
                    return Err(LcuError::InvalidInfo("待选奖励没有可选项".into()));
                }
                self.post_json(
                    &format!("/lol-rewards/v1/grants/{}/select", item.id),
                    &serde_json::json!({
                        "grantId": item.id,
                        "rewardGroupId": item.group_id,
                        "selections": selections,
                    }),
                )
            }
            "mission" => {
                let mut reward_groups: Vec<String> = Vec::new();
                for key in resolve_keys() {
                    if !key.is_empty() && !reward_groups.contains(&key) {
                        reward_groups.push(key);
                    }
                }
                if reward_groups.is_empty() {
                    return Err(LcuError::InvalidInfo("任务没有可选奖励组".into()));
                }
                self.put_json(
                    &format!("/lol-missions/v1/player/{}", item.id),
                    &serde_json::json!({ "rewardGroups": reward_groups }),
                )
            }
            "event" => self.post_empty(&format!("/lol-event-hub/v1/events/{}/reward-track/claim-all", item.id)),
            other => Err(LcuError::InvalidInfo(format!("未知的领取类型: {other}"))),
        }
    }

    /// One-click claim of everything returned by `claim_overview`.
    pub fn claim_all(&self) -> Result<ClaimOutcome, LcuError> {
        self.claim_all_with_selections(&HashMap::new())
    }

    /// One-click claim of everything returned by `claim_overview`, respecting
    /// any custom option selections keyed by `(kind, id)` → `"kind:id"`.
    pub fn claim_all_with_selections(&self, selections: &HashMap<String, Vec<String>>) -> Result<ClaimOutcome, LcuError> {
        let overview = self.claim_overview()?;
        let mut outcome = ClaimOutcome::default();
        for item in &overview.items {
            let key = format!("{}:{}", item.kind, item.id);
            let custom = selections.get(&key).map(Vec::as_slice);
            match self.claim_reward_with_keys(item, custom) {
                Ok(()) => outcome.claimed.push(item.summary()),
                Err(error) => outcome.failures.push(format!("{}：{}", item.title, error)),
            }
            std::thread::sleep(Duration::from_millis(120));
        }
        Ok(outcome)
    }
}

/// Request body for creating a custom game lobby. Mirrors what the League
/// client's custom-game screen sends (including the fields that are easy to
/// miss and cause `INVALID_LOBBY`: top-level `queueId`, `hidePublicly`,
/// `spectatorDelayEnabled` and `aramMapMutator`).
pub fn custom_lobby_body(queue_id: i64, game_mode: &str, map_id: i64, lobby_name: &str) -> serde_json::Value {
    let name = lobby_name.trim();
    let name = if name.is_empty() { "Air 的对局" } else { name };
    serde_json::json!({
        "customGameLobby": {
            "configuration": {
                "gameMode": game_mode,
                "gameMutator": "",
                "gameServerRegion": "",
                "mapId": map_id,
                "mutators": { "id": queue_id },
                "spectatorPolicy": "AllAllowed",
                "spectatorDelayEnabled": true,
                "teamSize": 5,
                "hidePublicly": false,
                "aramMapMutator": "NONE"
            },
            "lobbyName": name,
            "hidePublicly": false,
            "lobbyPassword": null
        },
        "queueId": queue_id
    })
}

/// Parse `GET /lol-matchmaking/v1/ready-check`.
pub fn parse_ready_check(body: &str) -> Result<ReadyCheckInfo, serde_json::Error> {
    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase")]
    struct RawReadyCheck {
        #[serde(default)]
        state: String,
        #[serde(default)]
        player_response: String,
    }
    let raw: RawReadyCheck = serde_json::from_str(body)?;
    Ok(ReadyCheckInfo { state: raw.state, player_response: raw.player_response })
}

/// Parse `GET /lol-champ-select/v1/skin-carousel-skins` into selectable skins:
/// only unlocked, enabled skins and chromas are kept; the base skin and owned
/// skins come first in LCU order.
pub fn parse_carousel_skins(body: &str) -> Result<Vec<SkinOption>, serde_json::Error> {
    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase")]
    struct RawSkin {
        #[serde(default)]
        id: i64,
        #[serde(default)]
        name: String,
        #[serde(default)]
        unlocked: bool,
        #[serde(default)]
        disabled: bool,
        #[serde(default)]
        is_base: bool,
        #[serde(default)]
        tile_path: String,
        #[serde(default)]
        splash_path: String,
        #[serde(default)]
        child_skins: Vec<RawChildSkin>,
    }
    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase")]
    struct RawChildSkin {
        #[serde(default)]
        id: i64,
        #[serde(default)]
        name: String,
        #[serde(default)]
        unlocked: bool,
        #[serde(default)]
        disabled: bool,
        #[serde(default)]
        tile_path: String,
        #[serde(default)]
        splash_path: String,
        #[serde(default)]
        chroma_preview_path: String,
    }
    fn pick_path(tile: &str, splash: &str) -> String {
        for candidate in [tile, splash] {
            if !candidate.trim().is_empty() {
                return candidate.trim().to_owned();
            }
        }
        String::new()
    }

    let raw: Vec<RawSkin> = serde_json::from_str(body)?;
    let mut out = Vec::new();
    for skin in raw {
        if skin.id > 0 && skin.unlocked && !skin.disabled {
            out.push(SkinOption {
                id: skin.id,
                name: if skin.name.trim().is_empty() { format!("皮肤 {}", skin.id) } else { skin.name.trim().to_owned() },
                is_child: false,
                is_base: skin.is_base,
                preview_path: pick_path(&skin.tile_path, &skin.splash_path),
            });
        }
        for child in skin.child_skins {
            if child.id > 0 && child.unlocked && !child.disabled {
                let preview = if child.chroma_preview_path.trim().is_empty() {
                    pick_path(&child.tile_path, &child.splash_path)
                } else {
                    child.chroma_preview_path.trim().to_owned()
                };
                out.push(SkinOption {
                    id: child.id,
                    name: if child.name.trim().is_empty() {
                        format!("炫彩 {}", child.id)
                    } else {
                        child.name.trim().to_owned()
                    },
                    is_child: true,
                    is_base: false,
                    preview_path: preview,
                });
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawAugment {
    #[serde(default)]
    id: i64,
    #[serde(default, rename = "nameTRA")]
    name_tra: String,
    #[serde(default)]
    augment_name_id: String,
    #[serde(default)]
    summary_description: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    augment_small_icon_path: String,
    #[serde(default)]
    rarity: String,
}

/// Parse the client's `cherry-augments.json` catalog into id → metadata.
pub fn parse_augment_catalog(body: &str) -> Result<HashMap<u32, AugmentInfo>, serde_json::Error> {
    let raw: Vec<RawAugment> = serde_json::from_str(body)?;
    let mut out = HashMap::new();
    for entry in raw {
        let Ok(id) = u32::try_from(entry.id) else {
            continue;
        };
        if id == 0 {
            continue;
        }
        let name = if !entry.name_tra.trim().is_empty() {
            entry.name_tra.trim().to_owned()
        } else if !entry.augment_name_id.trim().is_empty() {
            entry.augment_name_id.trim().to_owned()
        } else {
            format!("海克斯 {id}")
        };
        out.insert(
            id,
            AugmentInfo {
                id,
                name,
                rarity: entry.rarity.trim().to_owned(),
                icon_path: entry.augment_small_icon_path.trim().to_owned(),
                description: crate::catalogs::plain_text(if !entry.summary_description.trim().is_empty() {
                    &entry.summary_description
                } else {
                    &entry.description
                }),
            },
        );
    }
    Ok(out)
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawLobby {
    #[serde(default)]
    game_config: RawLobbyConfig,
    #[serde(default)]
    members: Vec<RawLobbyMember>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawLobbyConfig {
    #[serde(default)]
    queue_id: u32,
    #[serde(default)]
    game_mode: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawLobbyMember {
    #[serde(default)]
    puuid: String,
    #[serde(default)]
    summoner_id: i64,
    #[serde(default)]
    game_name: String,
    #[serde(default)]
    tag_line: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    summoner_name: String,
    #[serde(default)]
    summoner_icon_id: i64,
    #[serde(default)]
    summoner_level: u32,
    #[serde(default)]
    is_spectator: bool,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawGameflow {
    #[serde(default)]
    game_data: RawGameData,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawGameData {
    #[serde(default)]
    queue: RawQueue,
    #[serde(default)]
    team_one: Vec<RawTeamPlayer>,
    #[serde(default)]
    team_two: Vec<RawTeamPlayer>,
    #[serde(default)]
    player_champion_selections: Vec<RawChampionSelection>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawQueue {
    #[serde(default)]
    id: u32,
    #[serde(default, rename = "type")]
    game_type: String,
    #[serde(default)]
    mode: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawTeamPlayer {
    #[serde(default)]
    puuid: String,
    #[serde(default)]
    summoner_id: i64,
    #[serde(default)]
    champion_id: i64,
    #[serde(default)]
    selected_position: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawChampionSelection {
    #[serde(default)]
    puuid: String,
    #[serde(default)]
    champion_id: i64,
}

/// Only the five SR roles have a meaningful label; NONE / empty stay blank.
fn roster_position(position: &str) -> String {
    match position.trim().to_ascii_lowercase().as_str() {
        "top" | "jungle" | "middle" | "bottom" | "utility" => position_label(position),
        _ => String::new(),
    }
}

fn riot_id(game_name: &str, tag_line: &str) -> String {
    let name = game_name.trim();
    let tag = tag_line.trim();
    if name.is_empty() {
        String::new()
    } else if tag.is_empty() {
        name.to_owned()
    } else {
        format!("{name} #{tag}")
    }
}

/// Parse `GET /lol-lobby/v2/lobby` into the lobby roster (self first, spectators skipped).
pub fn parse_lobby_roster(body: &str, self_puuid: &str) -> Result<LiveGameInfo, serde_json::Error> {
    let raw: RawLobby = serde_json::from_str(body)?;
    let queue_id = raw.game_config.queue_id;
    let game_mode = raw.game_config.game_mode.clone();
    let mut my_team: Vec<LivePlayer> = raw
        .members
        .iter()
        .filter(|member| !member.is_spectator)
        .map(|member| {
            let puuid = member.puuid.trim().to_owned();
            let mut name = riot_id(&member.game_name, &member.tag_line);
            if name.is_empty() {
                name = member.display_name.trim().to_owned();
            }
            if name.is_empty() {
                name = member.summoner_name.trim().to_owned();
            }
            LivePlayer {
                is_self: !puuid.is_empty() && puuid == self_puuid,
                puuid,
                summoner_id: member.summoner_id,
                name,
                profile_icon_id: member.summoner_icon_id,
                level: member.summoner_level,
                ..Default::default()
            }
        })
        .collect();
    my_team.sort_by_key(|player| !player.is_self);
    let count = my_team.len();
    Ok(LiveGameInfo {
        kind: "Lobby".to_owned(),
        queue: queue_label(queue_id, &game_mode),
        game_mode,
        note: format!("房间内 {count} 名玩家"),
        my_team,
        enemy_team: Vec::new(),
        enemy_hidden: false,
    })
}

/// Parse `GET /lol-champ-select/v1/session` into my line-up and the opposing
/// line-up. The client hides opponents during champion select: entries without
/// a puuid become placeholders.
pub fn parse_champ_select_roster(body: &str, self_puuid: &str) -> Result<LiveGameInfo, serde_json::Error> {
    let session: ChampSelectSession = serde_json::from_str(body)?;
    let mut my_team: Vec<LivePlayer> = session
        .my_team
        .iter()
        .map(|member| {
            let is_self = member.cell_id == session.local_player_cell_id;
            let puuid = if !member.puuid.trim().is_empty() {
                member.puuid.trim().to_owned()
            } else if is_self && !self_puuid.is_empty() {
                self_puuid.to_owned()
            } else {
                String::new()
            };
            LivePlayer {
                puuid,
                summoner_id: member.summoner_id,
                champion_id: member.champion_id,
                position: roster_position(&member.assigned_position),
                is_self,
                ..Default::default()
            }
        })
        .collect();
    my_team.sort_by_key(|player| !player.is_self);

    let total = if session.their_team.is_empty() { 5 } else { session.their_team.len() };
    let mut enemy_team: Vec<LivePlayer> = Vec::with_capacity(total);
    let mut any_visible = false;
    for index in 0..total {
        let member = session.their_team.get(index);
        let puuid = member.map(|m| m.puuid.trim().to_owned()).unwrap_or_default();
        if puuid.is_empty() {
            enemy_team.push(LivePlayer {
                name: format!("对手 {}", index + 1),
                summoner_id: member.map_or(0, |m| m.summoner_id),
                champion_id: member.map_or(0, |m| m.champion_id),
                position: member.map_or_else(String::new, |m| roster_position(&m.assigned_position)),
                is_enemy: true,
                hidden: true,
                ..Default::default()
            });
        } else {
            any_visible = true;
            let member = member.expect("member exists when puuid is set");
            enemy_team.push(LivePlayer {
                puuid,
                summoner_id: member.summoner_id,
                champion_id: member.champion_id,
                position: roster_position(&member.assigned_position),
                is_enemy: true,
                ..Default::default()
            });
        }
    }
    let count = my_team.len();
    Ok(LiveGameInfo {
        kind: "ChampSelect".to_owned(),
        queue: String::new(),
        game_mode: String::new(),
        note: format!("我方 {count} 人"),
        my_team,
        enemy_team,
        enemy_hidden: !any_visible,
    })
}

/// Parse `GET /lol-gameflow/v1/session`: queue label plus both teams of a
/// running game (teamOne/teamTwo). Whichever side holds the local player is
/// treated as our team; the champion may only be present in
/// `playerChampionSelections`.
pub fn parse_gameflow_roster(body: &str, self_puuid: &str) -> Result<LiveGameInfo, serde_json::Error> {
    let raw: RawGameflow = serde_json::from_str(body)?;
    let data = raw.game_data;
    let queue_id = data.queue.id;
    let game_mode = if !data.queue.mode.trim().is_empty() {
        data.queue.mode.clone()
    } else {
        data.queue.game_type.clone()
    };
    let mut picks: HashMap<String, i64> = HashMap::new();
    for selection in &data.player_champion_selections {
        let puuid = selection.puuid.trim();
        if !puuid.is_empty() && selection.champion_id > 0 {
            picks.insert(puuid.to_owned(), selection.champion_id);
        }
    }
    let build = |players: &[RawTeamPlayer]| -> Vec<LivePlayer> {
        players
            .iter()
            .map(|player| {
                let puuid = player.puuid.trim().to_owned();
                let champion_id = if player.champion_id > 0 {
                    player.champion_id
                } else {
                    picks.get(&puuid).copied().unwrap_or(0)
                };
                LivePlayer {
                    is_self: !puuid.is_empty() && puuid == self_puuid,
                    puuid,
                    summoner_id: player.summoner_id,
                    champion_id,
                    position: roster_position(&player.selected_position),
                    ..Default::default()
                }
            })
            .collect()
    };
    let team_one = build(&data.team_one);
    let team_two = build(&data.team_two);
    let self_in_two = team_two.iter().any(|player| player.is_self);
    let self_in_one = team_one.iter().any(|player| player.is_self);
    let (mut my_team, mut enemy_team) = if self_in_two && !self_in_one {
        (team_two, team_one)
    } else {
        (team_one, team_two)
    };
    for player in enemy_team.iter_mut() {
        player.is_enemy = true;
        player.is_self = false;
    }
    for player in my_team.iter_mut() {
        player.is_enemy = false;
    }
    let note = format!("我方 {} 人 · 敌方 {} 人", my_team.len(), enemy_team.len());
    Ok(LiveGameInfo {
        kind: "InProgress".to_owned(),
        queue: queue_label(queue_id, &game_mode),
        game_mode,
        note,
        my_team,
        enemy_team,
        enemy_hidden: false,
    })
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawGrant {
    #[serde(default)]
    info: RawGrantInfo,
    #[serde(default)]
    reward_group: RawRewardGroup,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawGrantInfo {
    #[serde(default)]
    id: String,
    #[serde(default)]
    status: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawRewardGroup {
    #[serde(default)]
    id: String,
    #[serde(default)]
    localizations: RawLocalizedText,
    #[serde(default)]
    selection_strategy_config: RawSelectionStrategy,
    #[serde(default)]
    rewards: Vec<RawGrantReward>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawLocalizedText {
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawSelectionStrategy {
    #[serde(default)]
    max_selections_allowed: u32,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawGrantReward {
    #[serde(default)]
    id: String,
    #[serde(default)]
    quantity: u32,
    #[serde(default)]
    localizations: RawLocalizedText,
    #[serde(default)]
    media: RawClaimMedia,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawClaimMedia {
    #[serde(default)]
    icon_url: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawMission {
    #[serde(default)]
    id: String,
    #[serde(default)]
    internal_name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    mission_line_text: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    reward_strategy: RawMissionStrategy,
    #[serde(default)]
    rewards: Vec<RawMissionReward>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawMissionStrategy {
    #[serde(default)]
    select_max_group_count: u32,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawMissionReward {
    #[serde(default)]
    reward_group: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    icon_url: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawEventHubEvent {
    #[serde(default)]
    event_id: String,
    #[serde(default)]
    event_info: RawEventInfo,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawEventInfo {
    #[serde(default)]
    event_name: String,
    #[serde(default)]
    event_icon: String,
    #[serde(default)]
    nav_bar_icon: String,
    #[serde(default)]
    unclaimed_reward_count: u32,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawEventRewardTrackItem {
    #[serde(default)]
    reward_options: Vec<RawEventRewardOption>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawEventRewardOption {
    #[serde(default)]
    state: String,
    #[serde(default)]
    reward_name: String,
    #[serde(default)]
    reward_group_id: String,
    #[serde(default)]
    reward_description: String,
    #[serde(default)]
    thumb_icon_path: String,
}

/// Only raster client asset paths can be rendered by the image loader.
fn raster_icon_path(path: &str) -> String {
    let trimmed = path.trim();
    let lower = trimmed.to_ascii_lowercase();
    if (lower.starts_with("/lol-game-data/assets/") || lower.starts_with("http"))
        && [".png", ".jpg", ".jpeg", ".webp"].iter().any(|ext| lower.ends_with(ext))
    {
        trimmed.to_owned()
    } else {
        String::new()
    }
}

fn clean_label(value: &str, fallback: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() { fallback.to_owned() } else { trimmed.to_owned() }
}

/// Parse `GET /lol-rewards/v1/grants?status=PENDING_SELECTION` into claimable
/// grants (the client filters the status again defensively).
pub fn parse_claim_grants(body: &str) -> Result<Vec<ClaimableReward>, serde_json::Error> {
    let raw: Vec<RawGrant> = serde_json::from_str(body)?;
    Ok(raw
        .into_iter()
        .filter(|grant| grant.info.status.eq_ignore_ascii_case("PENDING_SELECTION"))
        .filter_map(|grant| {
            let id = grant.info.id.trim().to_owned();
            if id.is_empty() {
                return None;
            }
            let options: Vec<ClaimOption> = grant
                .reward_group
                .rewards
                .into_iter()
                .filter(|reward| !reward.id.trim().is_empty())
                .map(|reward| ClaimOption {
                    key: reward.id.trim().to_owned(),
                    label: clean_label(&reward.localizations.title, "奖励"),
                    quantity: reward.quantity,
                    icon_path: raster_icon_path(&reward.media.icon_url),
                })
                .collect();
            let icon_path = options.iter().map(|option| option.icon_path.clone()).find(|path| !path.is_empty()).unwrap_or_default();
            let max_selections = if grant.reward_group.selection_strategy_config.max_selections_allowed > 0 {
                grant.reward_group.selection_strategy_config.max_selections_allowed
            } else {
                options.len() as u32
            };
            Some(ClaimableReward {
                kind: "grant".to_owned(),
                id,
                group_id: grant.reward_group.id.trim().to_owned(),
                title: clean_label(&grant.reward_group.localizations.title, "待选奖励"),
                detail: grant.reward_group.localizations.description.trim().to_owned(),
                max_selections,
                options,
                icon_path,
                unclaimed: 0,
            })
        })
        .collect())
}

/// Parse `GET /lol-missions/v1/missions`, keeping only missions that wait for
/// a reward choice (`SELECT_REWARDS`).
pub fn parse_claim_missions(body: &str) -> Result<Vec<ClaimableReward>, serde_json::Error> {
    let raw: Vec<RawMission> = serde_json::from_str(body)?;
    Ok(raw
        .into_iter()
        .filter(|mission| mission.status.eq_ignore_ascii_case("SELECT_REWARDS"))
        .filter_map(|mission| {
            let id = mission.id.trim().to_owned();
            if id.is_empty() {
                return None;
            }
            let options: Vec<ClaimOption> = mission
                .rewards
                .into_iter()
                .filter(|reward| !reward.reward_group.trim().is_empty())
                .map(|reward| {
                    let group = reward.reward_group.trim().to_owned();
                    ClaimOption {
                        key: group.clone(),
                        label: clean_label(&reward.description, &group),
                        quantity: 1,
                        icon_path: raster_icon_path(&reward.icon_url),
                    }
                })
                .collect();
            let icon_path = options.iter().map(|option| option.icon_path.clone()).find(|path| !path.is_empty()).unwrap_or_default();
            let detail = if !mission.mission_line_text.trim().is_empty() {
                mission.mission_line_text.trim().to_owned()
            } else {
                mission.description.trim().to_owned()
            };
            let max_selections = if mission.reward_strategy.select_max_group_count > 0 {
                mission.reward_strategy.select_max_group_count
            } else {
                1
            };
            Some(ClaimableReward {
                kind: "mission".to_owned(),
                id,
                group_id: String::new(),
                title: clean_label(&mission.internal_name, "任务奖励"),
                detail,
                max_selections,
                options,
                icon_path,
                unclaimed: 0,
            })
        })
        .collect())
}

/// Parse `GET /lol-event-hub/v1/events`, keeping events with unclaimed rewards.
pub fn parse_claim_events(body: &str) -> Result<Vec<ClaimableReward>, serde_json::Error> {
    let raw: Vec<RawEventHubEvent> = serde_json::from_str(body)?;
    Ok(raw
        .into_iter()
        .filter(|event| event.event_info.unclaimed_reward_count > 0 && !event.event_id.trim().is_empty())
        .map(|event| {
            let unclaimed = event.event_info.unclaimed_reward_count;
            let mut icon_path = raster_icon_path(&event.event_info.event_icon);
            if icon_path.is_empty() {
                icon_path = raster_icon_path(&event.event_info.nav_bar_icon);
            }
            ClaimableReward {
                kind: "event".to_owned(),
                id: event.event_id.trim().to_owned(),
                group_id: String::new(),
                title: clean_label(&event.event_info.event_name, "活动奖励"),
                detail: format!("{unclaimed} 个可领取奖励"),
                max_selections: 0,
                options: Vec::new(),
                icon_path,
                unclaimed,
            }
        })
        .collect())
}

/// Parse reward options of an event hub reward track (`items` / `bonus-items`),
/// keeping only options that still wait to be selected (`Unselected`).
pub fn parse_claim_event_options(body: &str) -> Result<Vec<ClaimOption>, serde_json::Error> {
    let raw: Vec<RawEventRewardTrackItem> = serde_json::from_str(body)?;
    let mut out = Vec::new();
    for item in raw {
        for option in item.reward_options {
            if option.state.eq_ignore_ascii_case("Unselected") {
                out.push(ClaimOption {
                    key: option.reward_group_id.trim().to_owned(),
                    label: if !option.reward_name.trim().is_empty() {
                        option.reward_name.trim().to_owned()
                    } else {
                        option.reward_description.trim().to_owned()
                    },
                    quantity: 1,
                    icon_path: raster_icon_path(&option.thumb_icon_path),
                });
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ChampSelectSession {
    #[serde(default)]
    my_team: Vec<ChampSelectMember>,
    #[serde(default)]
    their_team: Vec<ChampSelectMember>,
    #[serde(default)]
    local_player_cell_id: i64,
    #[serde(default)]
    bench_champions: Vec<RawBenchChampion>,
    #[serde(default)]
    bench_enabled: bool,
    #[serde(default)]
    allow_subset_champion_picks: bool,
    #[serde(default)]
    allow_rerolling: bool,
    #[serde(default)]
    rerolls_remaining: u32,
    #[serde(default)]
    allow_skin_selection: bool,
    #[serde(default)]
    is_spectating: bool,
    #[serde(default)]
    timer: RawTimer,
    #[serde(default)]
    actions: Vec<Vec<RawAction>>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawAction {
    // LCU actions call the identifier simply `id` (not `actionId`).
    #[serde(default, rename = "id")]
    action_id: i64,
    #[serde(default)]
    actor_cell_id: i64,
    #[serde(default)]
    completed: bool,
    #[serde(default)]
    is_in_progress: bool,
    #[serde(default, rename = "type")]
    action_type: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawTimer {
    #[serde(default)]
    phase: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawBenchChampion {
    #[serde(default)]
    champion_id: i64,
    #[serde(default)]
    is_priority: bool,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawSkinSelectorInfo {
    #[serde(default)]
    selected_skin_id: i64,
    #[serde(default)]
    skin_selection_disabled: bool,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ChampSelectMember {
    #[serde(default)]
    cell_id: i64,
    #[serde(default)]
    summoner_id: i64,
    #[serde(default)]
    puuid: String,
    #[serde(default)]
    champion_id: i64,
    #[serde(default)]
    selected_skin_id: i64,
    #[serde(default)]
    assigned_position: String,
}

#[derive(Debug, Deserialize, Default)]
struct ChampionSummaryEntry {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    alias: String,
}

/// One row of the client's item / summoner-spell catalogs.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IconIndexEntry {
    #[serde(default)]
    pub id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// e.g. /lol-game-data/assets/ASSETS/Items/Icons2D/2503_BlackfireTorch64.png
    #[serde(default)]
    pub icon_path: String,
    #[serde(default)]
    pub price: Option<i64>,
    #[serde(default)]
    pub price_total: Option<i64>,
    #[serde(default)]
    pub cooldown: Option<f64>,
}

/// True when `parse_matches` / `parse_match_detail` had to fall back to `英雄 {id}`.
fn is_generic_champion(champion_id: u32, champion: &str) -> bool {
    champion_id > 0
        && champion
            .strip_prefix("英雄 ")
            .and_then(|rest| rest.parse::<u32>().ok())
            == Some(champion_id)
}

fn build_champion_map(entries: Vec<ChampionSummaryEntry>) -> HashMap<u32, String> {
    entries
        .into_iter()
        .filter(|entry| entry.id > 0 && !entry.name.trim().is_empty())
        .filter_map(|entry| u32::try_from(entry.id).ok().map(|id| (id, entry.name)))
        .collect()
}

fn position_label(position: &str) -> String {
    match position.trim().to_ascii_lowercase().as_str() {
        "top" => "上单".to_owned(),
        "jungle" => "打野".to_owned(),
        "middle" => "中单".to_owned(),
        "bottom" => "下路".to_owned(),
        "utility" => "辅助".to_owned(),
        "" => "待定".to_owned(),
        other => other.to_ascii_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_localized_champion_map() {
        let entries = vec![
            ChampionSummaryEntry { id: -1, name: "无".into(), ..Default::default() },
            ChampionSummaryEntry { id: 136, name: "铸星龙王".into(), ..Default::default() },
            ChampionSummaryEntry { id: 103, name: "九尾妖狐".into(), ..Default::default() },
            ChampionSummaryEntry { id: 0, name: "空".into(), ..Default::default() },
            ChampionSummaryEntry { id: 147, name: "  ".into(), ..Default::default() },
        ];
        let map = build_champion_map(entries);
        assert_eq!(map.len(), 2);
        assert_eq!(map.get(&136).map(String::as_str), Some("铸星龙王"));
        assert!(is_generic_champion(136, "英雄 136"));
        assert!(!is_generic_champion(136, "铸星龙王"));
        assert!(!is_generic_champion(0, "英雄 0"));
    }

    #[test]
    fn keeps_only_unlocked_skins_and_chromas() {
        let body = r#"[
            {"id":147000,"name":"经典","unlocked":true,"disabled":false,"isBase":true,
             "tilePath":"/lol-game-data/assets/v1/champion-tiles/147/147000.jpg","splashPath":"/lol-game-data/assets/v1/champion-splashes/147/147000.jpg",
             "childSkins":[{"id":147001,"name":"星籁歌姬 紫","unlocked":true,"disabled":false,
                            "chromaPreviewPath":"/lol-game-data/assets/v1/champion-chroma-images/147/147001.png","tilePath":""}]},
            {"id":147002,"name":"未拥有","unlocked":false,"disabled":false,"tilePath":"/x.jpg","childSkins":[]},
            {"id":147003,"name":"已禁用","unlocked":true,"disabled":true,"tilePath":"/y.jpg","childSkins":[]},
            {"id":147004,"name":"星籁歌姬","unlocked":true,"disabled":false,"isBase":false,
             "tilePath":"","splashPath":"/lol-game-data/assets/v1/champion-splashes/147/147004.jpg","childSkins":[]},
            {"id":0,"name":"坏数据","unlocked":true,"disabled":false,"childSkins":[]}
        ]"#;
        let skins = parse_carousel_skins(body).unwrap();
        let ids: Vec<i64> = skins.iter().map(|skin| skin.id).collect();
        assert_eq!(ids, vec![147000, 147001, 147004]);
        assert!(skins[0].is_base);
        assert_eq!(skins[0].preview_path, "/lol-game-data/assets/v1/champion-tiles/147/147000.jpg");
        assert!(skins[1].is_child);
        assert_eq!(skins[1].preview_path, "/lol-game-data/assets/v1/champion-chroma-images/147/147001.png");
        assert_eq!(skins[2].preview_path, "/lol-game-data/assets/v1/champion-splashes/147/147004.jpg");
        assert!(parse_carousel_skins("[]").unwrap().is_empty());
    }

    #[test]
    fn custom_lobby_body_matches_the_client_payload() {
        let body = custom_lobby_body(3270, "KIWI", 12, "  ");
        assert_eq!(body["queueId"], 3270);
        let lobby = &body["customGameLobby"];
        assert_eq!(lobby["lobbyName"], "Air 的对局");
        assert_eq!(lobby["hidePublicly"], false);
        assert!(lobby["lobbyPassword"].is_null());
        let config = &lobby["configuration"];
        assert_eq!(config["gameMode"], "KIWI");
        assert_eq!(config["mapId"], 12);
        assert_eq!(config["mutators"]["id"], 3270);
        assert_eq!(config["teamSize"], 5);
        assert_eq!(config["spectatorPolicy"], "AllAllowed");
        assert_eq!(config["spectatorDelayEnabled"], true);
        assert_eq!(config["hidePublicly"], false);
        assert_eq!(config["aramMapMutator"], "NONE");
        assert_eq!(config["gameServerRegion"], "");

        let named = custom_lobby_body(3270, "KIWI", 12, " 我的对局 ");
        assert_eq!(named["customGameLobby"]["lobbyName"], "我的对局");
    }

    #[test]
    fn parses_ready_check_state() {
        let info = parse_ready_check(r#"{"state":"InProgress","playerResponse":"Accepted","declinerIds":[],"timer":10}"#).unwrap();
        assert!(info.accepted());
        assert!(!info.declined());
        let info = parse_ready_check(r#"{"state":"InProgress","playerResponse":"None"}"#).unwrap();
        assert!(!info.accepted() && !info.declined());
        // Missing fields are tolerated.
        assert_eq!(parse_ready_check("{}").unwrap(), ReadyCheckInfo::default());
    }

    #[test]
    fn parses_lobby_roster_with_self_first() {
        let body = r#"{
            "gameConfig": {"queueId": 3270, "gameMode": "KIWI", "mapId": 12},
            "members": [
                {"puuid": "ally", "summonerId": 2, "gameName": "雾雨", "tagLine": "2871", "summonerIconId": 782, "summonerLevel": 287},
                {"puuid": "me", "summonerId": 1, "gameName": "星籁歌姬", "tagLine": "LIVE", "summonerIconId": 29, "summonerLevel": 688},
                {"puuid": "spec", "summonerId": 3, "displayName": "观众", "isSpectator": true}
            ]
        }"#;
        let info = parse_lobby_roster(body, "me").unwrap();
        assert_eq!(info.kind, "Lobby");
        assert_eq!(info.queue, "海克斯大乱斗");
        assert_eq!(info.my_team.len(), 2);
        assert!(info.my_team[0].is_self);
        assert_eq!(info.my_team[0].display_name(), "星籁歌姬 #LIVE");
        assert_eq!(info.my_team[1].display_name(), "雾雨 #2871");
        assert_eq!(info.my_team[1].profile_icon_id, 782);
        assert!(info.enemy_team.is_empty());
        assert!(!info.enemy_hidden);
    }

    #[test]
    fn parses_champ_select_roster_with_hidden_enemies() {
        let body = r#"{
            "localPlayerCellId": 1,
            "myTeam": [
                {"cellId": 0, "summonerId": 11, "championId": 103, "assignedPosition": "top", "puuid": "ally"},
                {"cellId": 1, "summonerId": 12, "championId": 147, "assignedPosition": "middle"}
            ],
            "theirTeam": [
                {"cellId": 5, "summonerId": 21, "championId": 0, "assignedPosition": ""}
            ]
        }"#;
        let info = parse_champ_select_roster(body, "me").unwrap();
        assert_eq!(info.kind, "ChampSelect");
        assert_eq!(info.my_team.len(), 2);
        assert!(info.my_team[0].is_self);
        assert_eq!(info.my_team[0].puuid, "me");
        assert_eq!(info.my_team[0].position, "中单");
        assert_eq!(info.my_team[1].puuid, "ally");
        assert_eq!(info.my_team[1].position, "上单");
        assert!(info.enemy_hidden);
        assert_eq!(info.enemy_team.len(), 1);
        assert!(info.enemy_team[0].hidden);
        assert_eq!(info.enemy_team[0].display_name(), "对手 1");
        // No theirTeam at all still yields the five hidden placeholders.
        let info = parse_champ_select_roster(r#"{"localPlayerCellId":0,"myTeam":[]}"#, "me").unwrap();
        assert!(info.enemy_hidden);
        assert_eq!(info.enemy_team.len(), 5);
        assert_eq!(info.enemy_team[4].display_name(), "对手 5");
    }

    #[test]
    fn parses_gameflow_teams_by_self_puuid() {
        let body = r#"{
            "gameData": {
                "queue": {"id": 2400, "type": "KIWI", "mode": "KIWI"},
                "teamOne": [{"puuid": "ally-1", "summonerId": 31, "championId": 103, "selectedPosition": "NONE"}],
                "teamTwo": [{"puuid": "me", "summonerId": 41, "championId": 0, "selectedPosition": "NONE"}],
                "playerChampionSelections": [{"puuid": "me", "championId": 147}]
            }
        }"#;
        let info = parse_gameflow_roster(body, "me").unwrap();
        assert_eq!(info.kind, "InProgress");
        assert_eq!(info.queue, "海克斯大乱斗");
        assert_eq!(info.my_team.len(), 1);
        assert!(info.my_team[0].is_self);
        assert_eq!(info.my_team[0].champion_id, 147);
        assert_eq!(info.my_team[0].position, "");
        assert_eq!(info.enemy_team.len(), 1);
        assert!(info.enemy_team[0].is_enemy);
        assert!(!info.enemy_hidden);
        assert!(info.has_enemy());
    }

    #[test]
    fn parses_claim_grants_missions_and_events() {
        let grants = r#"[
            {"info":{"id":"g1","status":"PENDING_SELECTION"},"rewardGroup":{"id":"rg1","localizations":{"title":"太空律动 奖励5","description":""},"selectionStrategyConfig":{"maxSelectionsAllowed":2},"rewards":[
                {"id":"r1","quantity":1,"localizations":{"title":"没法力，没问题"},"media":{"iconUrl":"/lol-game-data/assets/ASSETS/Loot/MockGrant1.png"}},
                {"id":"r2","quantity":80,"localizations":{"title":"80名气"},"media":{"iconUrl":""}}
            ]}},
            {"info":{"id":"g2","status":"FULFILLED"},"rewardGroup":{"id":"rg2","rewards":[{"id":"r3","localizations":{"title":"已完成"}}]}}
        ]"#;
        let parsed = parse_claim_grants(grants).unwrap();
        assert_eq!(parsed.len(), 1);
        let grant = &parsed[0];
        assert_eq!(grant.kind, "grant");
        assert_eq!(grant.id, "g1");
        assert_eq!(grant.group_id, "rg1");
        assert_eq!(grant.title, "太空律动 奖励5");
        assert_eq!(grant.max_selections, 2);
        assert_eq!(grant.options.len(), 2);
        assert_eq!(grant.chosen_options().len(), 2);
        assert_eq!(grant.options[1].quantity, 80);
        assert_eq!(grant.options[0].icon_path, "/lol-game-data/assets/ASSETS/Loot/MockGrant1.png");
        assert_eq!(grant.icon_path, "/lol-game-data/assets/ASSETS/Loot/MockGrant1.png");
        assert!(grant.options[1].icon_path.is_empty());

        let missions = r#"[
            {"id":"m1","internalName":"S3A2_Cyanide_1","status":"SELECT_REWARDS","missionLineText":"","rewardStrategy":{"selectMaxGroupCount":1},"rewards":[
                {"rewardGroup":"Reward_Group_0","description":"“Cyanide永存”头衔","iconUrl":"/lol-game-data/assets/ASSETS/Loot/Title_160x160.png"},
                {"rewardGroup":"Reward_Group_0","description":"德玛西亚皇子 嘉文四世 英雄","iconUrl":"/lol-game-data/assets/ASSETS/Characters/JarvanIV/splash_tile_0.jpg"}
            ]},
            {"id":"m2","internalName":"Done","status":"COMPLETED","rewards":[]}
        ]"#;
        let parsed = parse_claim_missions(missions).unwrap();
        assert_eq!(parsed.len(), 1);
        let mission = &parsed[0];
        assert_eq!(mission.kind, "mission");
        assert_eq!(mission.title, "S3A2_Cyanide_1");
        assert_eq!(mission.max_selections, 1);
        assert_eq!(mission.chosen_options().len(), 1);
        assert_eq!(mission.chosen_options()[0].key, "Reward_Group_0");
        assert_eq!(mission.options[1].label, "德玛西亚皇子 嘉文四世 英雄");
        assert_eq!(mission.icon_path, "/lol-game-data/assets/ASSETS/Loot/Title_160x160.png");
        assert_eq!(mission.options[1].icon_path, "/lol-game-data/assets/ASSETS/Characters/JarvanIV/splash_tile_0.jpg");

        let events = r#"[
            {"eventId":"e1","eventInfo":{"eventName":"第3赛季：全球总决赛(2026)","eventIcon":"","navBarIcon":"/lol-game-data/assets/ASSETS/Missions/Worlds2024_TrackerIcon.svg","unclaimedRewardCount":5}},
            {"eventId":"e2","eventInfo":{"eventName":"已领完","unclaimedRewardCount":0}}
        ]"#;
        let parsed = parse_claim_events(events).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].kind, "event");
        assert_eq!(parsed[0].id, "e1");
        assert_eq!(parsed[0].unclaimed, 5);
        assert_eq!(parsed[0].detail, "5 个可领取奖励");
        // SVG event icons are ignored because the image loader only renders raster icons.
        assert!(parsed[0].icon_path.is_empty());

        let items = r#"[
            {"rewardOptions":[
                {"state":"Unselected","rewardName":"神秘图标","rewardGroupId":"rg-a","rewardDescription":"","thumbIconPath":"/lol-game-data/assets/ASSETS/Seasons/Mystery_Icon_212x212.png"},
                {"state":"Selected","rewardName":"已选","rewardGroupId":"rg-b","rewardDescription":""},
                {"state":"Unselected","rewardName":"","rewardGroupId":"rg-c","rewardDescription":"英雄魔法引擎","thumbIconPath":"/lol-game-data/assets/ASSETS/Seasons/Capsule.png"}
            ]}
        ]"#;
        let options = parse_claim_event_options(items).unwrap();
        assert_eq!(options.len(), 2);
        assert_eq!(options[0].key, "rg-a");
        assert_eq!(options[0].label, "神秘图标");
        assert_eq!(options[0].icon_path, "/lol-game-data/assets/ASSETS/Seasons/Mystery_Icon_212x212.png");
        assert_eq!(options[1].label, "英雄魔法引擎");
        assert_eq!(options[1].icon_path, "/lol-game-data/assets/ASSETS/Seasons/Capsule.png");
    }

    #[test]
    fn claim_chosen_options_respects_max_selections() {
        let item = ClaimableReward {
            kind: "grant".into(),
            id: "g".into(),
            group_id: "rg".into(),
            title: "奖励".into(),
            max_selections: 2,
            options: vec![
                ClaimOption { key: "a".into(), label: "A".into(), quantity: 1, icon_path: String::new() },
                ClaimOption { key: "b".into(), label: "B".into(), quantity: 1, icon_path: String::new() },
                ClaimOption { key: "c".into(), label: "C".into(), quantity: 1, icon_path: String::new() },
            ],
            ..Default::default()
        };
        let chosen = item.chosen_options();
        assert_eq!(chosen.len(), 2);
        assert_eq!(chosen[0].key, "a");
        assert_eq!(chosen[1].key, "b");
        assert_eq!(item.summary(), "奖励（A、B）");
        // Missing max_selections falls back to a single choice.
        let single = ClaimableReward { max_selections: 0, ..item.clone() };
        assert_eq!(single.chosen_options().len(), 1);
    }

    #[test]
    fn parses_augment_catalog_with_chinese_names_and_rarity() {
        let body = r#"[
            {"id":1048,"augmentNameId":"JeweledGauntlet","nameTRA":"珠光护手","simpleNameTRA":"","summaryDescription":"","augmentSmallIconPath":"/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/JeweledGauntlet_small.png","augmentLargeIconPath":"/big.png","rarity":"kPrismatic","augmentDisplayTags":["kGeneral"]},
            {"id":1092,"augmentNameId":"Vulnerability","nameTRA":"","augmentSmallIconPath":"/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/Vulnerability_small.png","rarity":"kGold"},
            {"id":0,"nameTRA":"坏数据"}
        ]"#;
        let catalog = parse_augment_catalog(body).unwrap();
        assert_eq!(catalog.len(), 2);
        let first = catalog.get(&1048).unwrap();
        assert_eq!(first.name, "珠光护手");
        assert_eq!(first.rarity, "kPrismatic");
        assert_eq!(first.rarity_label(), "棱彩");
        assert_eq!(first.icon_path, "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/JeweledGauntlet_small.png");
        let second = catalog.get(&1092).unwrap();
        assert_eq!(second.name, "Vulnerability");
        assert_eq!(second.rarity_label(), "黄金");
        assert_eq!(AugmentInfo::default().rarity_label(), "");
    }
}
