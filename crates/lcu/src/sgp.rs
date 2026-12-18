//! Tencent SGP (Shard Gaming Platform) direct API client.
//!
//! LeagueAkari (LOL 阿卡丽) reads match history and profiles straight from
//! Tencent's SGP gateways using tokens handed to the local League Client:
//! * match history / game summaries / timelines use the entitlements token
//!   (\`accessToken\` from \`/entitlements/v1/token\`);
//! * summoner ledge / ranked stats use the league-session token
//!   (\`/lol-league-session/v1/league-session-token\`).
//!
//! Going straight to SGP gives us cross-region lookups (including 峡谷之巅),
//! hidden match histories, and full ten-player match summaries in one request.

use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;

use crate::client::LcuClient;
use crate::models::{
    MatchDetail, MatchPlayer, MatchSummary, MatchTeam, RANKED_QUEUES, RankedEntry, Summoner, queue_label,
    unranked_queue_entries,
};
use crate::rc;
use crate::search::{parse_query, ParsedQuery};
use crate::timeline::{MatchTimeline, TimelineFrame};

/// One Tencent SGP shard. \`id\` matches LeagueAkari's SGP server ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SgpServer {
    pub id: &'static str,
    /// Region sub-id used in SGP paths such as \`/regions/{sub}/...\`.
    pub sub: &'static str,
    /// Chinese display name.
    pub name: &'static str,
    /// \`https://{host}:21019\` gateway shared by common + match history.
    pub base: &'static str,
}

/// The playable Tencent shards, in the order shown in the region picker.
pub const SGP_SERVERS: [SgpServer; 9] = [
    SgpServer { id: "TENCENT_HN1", sub: "HN1", name: "艾欧尼亚", base: "https://hn1-k8s-sgp.lol.qq.com:21019" },
    SgpServer { id: "TENCENT_HN10", sub: "HN10", name: "黑色玫瑰", base: "https://hn10-k8s-sgp.lol.qq.com:21019" },
    SgpServer { id: "TENCENT_NJ100", sub: "NJ100", name: "联盟一区", base: "https://nj100-sgp.lol.qq.com:21019" },
    SgpServer { id: "TENCENT_GZ100", sub: "GZ100", name: "联盟二区", base: "https://gz100-sgp.lol.qq.com:21019" },
    SgpServer { id: "TENCENT_CQ100", sub: "CQ100", name: "联盟三区", base: "https://cq100-sgp.lol.qq.com:21019" },
    SgpServer { id: "TENCENT_TJ100", sub: "TJ100", name: "联盟四区", base: "https://tj100-sgp.lol.qq.com:21019" },
    SgpServer { id: "TENCENT_TJ101", sub: "TJ101", name: "联盟五区", base: "https://tj101-sgp.lol.qq.com:21019" },
    SgpServer { id: "TENCENT_BGP2", sub: "BGP2", name: "峡谷之巅", base: "https://bgp2-k8s-sgp.lol.qq.com:21019" },
    SgpServer { id: "TENCENT_PBE", sub: "PBE", name: "体验服", base: "https://pbe-sgp.lol.qq.com:21019" },
];

pub fn server_by_id(id: &str) -> Option<&'static SgpServer> {
    let id = id.trim();
    SGP_SERVERS.iter().find(|server| server.id == id)
}

pub fn server_by_sub(sub: &str) -> Option<&'static SgpServer> {
    let sub = sub.trim();
    SGP_SERVERS.iter().find(|server| server.sub.eq_ignore_ascii_case(sub))
}

/// Map the LCU platform id (e.g. \`NJ100\`) or \`TENCENT_…\` id to a server.
pub fn server_for_platform(platform_id: &str) -> Option<&'static SgpServer> {
    let platform = platform_id.trim().to_ascii_uppercase();
    if platform.is_empty() {
        return None;
    }
    server_by_id(&platform)
        .or_else(|| server_by_sub(&platform))
        .or_else(|| server_by_id(&format!("TENCENT_{platform}")))
}

pub fn server_name(id: &str) -> Option<&'static str> {
    server_by_id(id).map(|server| server.name)
}

/// Tokens borrowed from the running League Client. Never log or persist them.
#[derive(Debug, Clone)]
pub struct SgpTokens {
    pub entitlements: String,
    pub league_session: String,
}

#[derive(Debug, thiserror::Error)]
pub enum SgpError {
    #[error("SGP 网络请求失败，请检查网络后重试")]
    Http(#[from] reqwest::Error),
    #[error("SGP 返回 {status}: {body}")]
    Status { status: u16, body: String },
    #[error("无法解析 SGP 响应: {0}")]
    Json(#[from] serde_json::Error),
    #[error("未获取到 SGP 访问令牌: {0}")]
    Token(String),
    #[error("SGP 返回了空数据: {0}")]
    Empty(String),
}

/// Blocking SGP client. Create it on a worker thread, never on the UI thread.
pub struct SgpClient {
    http: reqwest::blocking::Client,
    entitlements: String,
    league_session: String,
}

impl SgpClient {
    pub fn new(tokens: SgpTokens) -> Result<Self, SgpError> {
        if tokens.entitlements.trim().is_empty() || tokens.league_session.trim().is_empty() {
            return Err(SgpError::Token("令牌为空".to_owned()));
        }
        let http = reqwest::blocking::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_millis(2_500))
            .timeout(Duration::from_secs(8))
            .build()?;
        Ok(Self { http, entitlements: tokens.entitlements, league_session: tokens.league_session })
    }

    pub fn from_lcu(client: &LcuClient) -> Result<Self, SgpError> {
        let entitlements = client.entitlements_token().map_err(|error| SgpError::Token(error.to_string()))?;
        let league_session =
            client.league_session_token().map_err(|error| SgpError::Token(error.to_string()))?;
        Self::new(SgpTokens { entitlements, league_session })
    }

    fn get(&self, url: &str, bearer: &str) -> Result<String, SgpError> {
        for attempt in 0..2 {
            let outcome = self
                .http
                .get(url)
                .bearer_auth(bearer)
                .header(reqwest::header::ACCEPT, "application/json")
                .send();
            match outcome {
                Ok(response) => {
                    let status = response.status();
                    let body = response.text()?;
                    if status.is_success() {
                        return Ok(body);
                    }
                    if status.is_server_error() && attempt == 0 {
                        continue;
                    }
                    let snippet: String = body.chars().take(200).collect();
                    return Err(SgpError::Status { status: status.as_u16(), body: snippet });
                }
                Err(error) => {
                    if attempt == 0 {
                        continue;
                    }
                    return Err(SgpError::Http(error));
                }
            }
        }
        unreachable!("retry loop always returns")
    }

    fn post_json<B: serde::Serialize>(&self, url: &str, bearer: &str, payload: &B) -> Result<String, SgpError> {
        for attempt in 0..2 {
            let outcome = self
                .http
                .post(url)
                .bearer_auth(bearer)
                .header(reqwest::header::ACCEPT, "application/json")
                .json(payload)
                .send();
            match outcome {
                Ok(response) => {
                    let status = response.status();
                    let body = response.text()?;
                    if status.is_success() {
                        return Ok(body);
                    }
                    if status.is_server_error() && attempt == 0 {
                        continue;
                    }
                    let snippet: String = body.chars().take(200).collect();
                    return Err(SgpError::Status { status: status.as_u16(), body: snippet });
                }
                Err(error) => {
                    if attempt == 0 {
                        continue;
                    }
                    return Err(SgpError::Http(error));
                }
            }
        }
        unreachable!("retry loop always returns")
    }

    /// Batch summoner profiles on one shard:
    /// POST /summoner-ledge/v1/regions/{sub}/summoners/puuids
    pub fn summoners_by_puuids(
        &self,
        server: &SgpServer,
        puuids: &[String],
    ) -> Result<Vec<SgpSummoner>, SgpError> {
        if puuids.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!("{}/summoner-ledge/v1/regions/{}/summoners/puuids", server.base, server.sub);
        let mut all = Vec::new();
        for chunk in puuids.chunks(100) {
            let body = self.post_json(&url, &self.league_session, &chunk)?;
            all.extend(parse_sgp_summoners(&body)?);
        }
        Ok(all)
    }

    /// Ranked standing of one player:
    /// GET /leagues-ledge/v2/rankedStats/puuid/{puuid}
    pub fn ranked_stats_for(&self, server: &SgpServer, puuid: &str) -> Result<Vec<RankedEntry>, SgpError> {
        let puuid = puuid.trim();
        if puuid.is_empty() {
            return Ok(unranked_queue_entries());
        }
        let url = format!("{}/leagues-ledge/v2/rankedStats/puuid/{puuid}", server.base);
        let body = self.get(&url, &self.league_session)?;
        Ok(parse_sgp_ranked(&body)?)
    }

    /// Match history summary (full ten-player stats per row):
    /// GET /match-history-query/v1/products/lol/player/{puuid}/SUMMARY
    pub fn match_history(
        &self,
        server: &SgpServer,
        puuid: &str,
        start_index: u32,
        count: u32,
    ) -> Result<SgpHistory, SgpError> {
        let puuid = puuid.trim();
        let url = format!(
            "{}/match-history-query/v1/products/lol/player/{puuid}/SUMMARY?startIndex={start_index}&count={count}&tag=&tagsQueryType=",
            server.base
        );
        let body = self.get(&url, &self.entitlements)?;
        Ok(parse_sgp_history(&body, puuid)?)
    }

    /// One game's full summary (all ten players + teams):
    /// GET /match-history-query/v1/products/lol/{sub}_{gameId}/SUMMARY
    pub fn game_detail(
        &self,
        server: &SgpServer,
        game_id: i64,
        owner_puuid: &str,
    ) -> Result<MatchDetail, SgpError> {
        let url = format!(
            "{}/match-history-query/v1/products/lol/{}_{game_id}/SUMMARY",
            server.base, server.sub
        );
        let body = self.get(&url, &self.entitlements)?;
        let detail = parse_sgp_game_detail(&body, owner_puuid)?;
        if detail.game_id <= 0 || detail.players.is_empty() {
            return Err(SgpError::Empty(format!("{}_{game_id}", server.sub)));
        }
        Ok(detail)
    }

    /// Minute-by-minute timeline (same frame shape as the LCU timeline):
    /// GET /match-history-query/v1/products/lol/{sub}_{gameId}/DETAILS
    pub fn game_timeline(&self, server: &SgpServer, game_id: i64) -> Result<MatchTimeline, SgpError> {
        let url = format!(
            "{}/match-history-query/v1/products/lol/{}_{game_id}/DETAILS",
            server.base, server.sub
        );
        let body = self.get(&url, &self.entitlements)?;
        Ok(parse_sgp_timeline(&body)?)
    }
}

/// Trimmed summoner-ledge profile.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SgpSummoner {
    #[serde(default)]
    pub puuid: String,
    #[serde(default)]
    pub profile_icon_id: i64,
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub privacy: String,
}

/// Match history page from SGP plus the owner's Riot ID recovered from the
/// same participants (summoner-ledge leaves \`name\` empty).
#[derive(Debug, Clone, Default)]
pub struct SgpHistory {
    pub matches: Vec<MatchSummary>,
    pub owner_name: Option<(String, String)>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawSgpParticipant {
    #[serde(default)]
    participant_id: u32,
    #[serde(default)]
    puuid: String,
    #[serde(default)]
    riot_id_game_name: String,
    #[serde(default)]
    riot_id_tagline: String,
    #[serde(default)]
    champion_id: u32,
    #[serde(default)]
    champion_name: String,
    #[serde(default)]
    team_id: u32,
    #[serde(default)]
    win: bool,
    #[serde(default)]
    kills: u32,
    #[serde(default)]
    deaths: u32,
    #[serde(default)]
    assists: u32,
    #[serde(default)]
    total_minions_killed: u32,
    #[serde(default)]
    neutral_minions_killed: u32,
    #[serde(default)]
    gold_earned: u32,
    #[serde(default)]
    total_damage_dealt_to_champions: u32,
    #[serde(default)]
    total_damage_taken: u32,
    #[serde(default)]
    physical_damage_dealt_to_champions: u32,
    #[serde(default)]
    magic_damage_dealt_to_champions: u32,
    #[serde(default)]
    true_damage_dealt_to_champions: u32,
    #[serde(default)]
    item0: u32,
    #[serde(default)]
    item1: u32,
    #[serde(default)]
    item2: u32,
    #[serde(default)]
    item3: u32,
    #[serde(default)]
    item4: u32,
    #[serde(default)]
    item5: u32,
    #[serde(default)]
    item6: u32,
    #[serde(default)]
    spell1_id: u32,
    #[serde(default)]
    spell2_id: u32,
    #[serde(default)]
    champ_level: u32,
    #[serde(default)]
    largest_multi_kill: u32,
    #[serde(default)]
    vision_score: u32,
    #[serde(default)]
    team_position: String,
    #[serde(default)]
    individual_position: String,
    #[serde(default)]
    player_augment1: u32,
    #[serde(default)]
    player_augment2: u32,
    #[serde(default)]
    player_augment3: u32,
    #[serde(default)]
    player_augment4: u32,
    #[serde(default)]
    player_augment5: u32,
    #[serde(default)]
    player_augment6: u32,
}

impl RawSgpParticipant {
    fn cs(&self) -> u32 {
        self.total_minions_killed.saturating_add(self.neutral_minions_killed)
    }

    fn items(&self) -> [u32; 7] {
        [self.item0, self.item1, self.item2, self.item3, self.item4, self.item5, self.item6]
    }

    fn augments(&self) -> Vec<u32> {
        [
            self.player_augment1,
            self.player_augment2,
            self.player_augment3,
            self.player_augment4,
            self.player_augment5,
            self.player_augment6,
        ]
        .into_iter()
        .filter(|id| *id > 0)
        .collect()
    }

    fn display_name(&self) -> String {
        let name = self.riot_id_game_name.trim();
        let tag = self.riot_id_tagline.trim();
        if name.is_empty() {
            format!("玩家 {}", self.participant_id)
        } else if tag.is_empty() {
            name.to_owned()
        } else {
            format!("{name} #{tag}")
        }
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawSgpObjective {
    #[serde(default)]
    first: bool,
    #[serde(default)]
    kills: u32,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawSgpObjectives {
    #[serde(default)]
    baron: RawSgpObjective,
    #[serde(default)]
    champion: RawSgpObjective,
    #[serde(default)]
    dragon: RawSgpObjective,
    #[serde(default)]
    inhibitor: RawSgpObjective,
    #[serde(default)]
    rift_herald: RawSgpObjective,
    #[serde(default)]
    tower: RawSgpObjective,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawSgpTeam {
    #[serde(default)]
    team_id: u32,
    #[serde(default)]
    win: bool,
    #[serde(default)]
    objectives: RawSgpObjectives,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawSgpGame {
    #[serde(default)]
    game_id: i64,
    #[serde(default)]
    game_creation: i64,
    #[serde(default)]
    game_duration: u32,
    #[serde(default)]
    game_mode: String,
    #[serde(default)]
    queue_id: u32,
    #[serde(default)]
    participants: Vec<RawSgpParticipant>,
    #[serde(default)]
    teams: Vec<RawSgpTeam>,
}

#[derive(Debug, Deserialize, Default)]
struct RawSgpEnvelope {
    #[serde(default)]
    json: Option<RawSgpGame>,
}

#[derive(Debug, Deserialize, Default)]
struct RawSgpHistory {
    #[serde(default)]
    games: Vec<RawSgpEnvelope>,
}

/// Parse POST /summoner-ledge/v1/regions/{sub}/summoners/puuids.
pub fn parse_sgp_summoners(body: &str) -> Result<Vec<SgpSummoner>, serde_json::Error> {
    serde_json::from_str(body)
}

/// Parse a match history SUMMARY page into list rows for \`puuid\`.
pub fn parse_sgp_history(body: &str, puuid: &str) -> Result<SgpHistory, serde_json::Error> {
    let raw: RawSgpHistory = serde_json::from_str(body)?;
    let owner = puuid.trim();
    let mut matches = Vec::new();
    let mut owner_name: Option<(String, String)> = None;
    for envelope in raw.games {
        let Some(game) = envelope.json else {
            continue;
        };
        let Some(me) = game
            .participants
            .iter()
            .find(|p| !owner.is_empty() && p.puuid.trim().eq_ignore_ascii_case(owner))
            .or_else(|| owner.is_empty().then(|| game.participants.first()).flatten())
        else {
            continue;
        };
        if owner_name.is_none() && !me.riot_id_game_name.trim().is_empty() {
            owner_name = Some((me.riot_id_game_name.trim().to_owned(), me.riot_id_tagline.trim().to_owned()));
        }
        let team_id = me.team_id;
        let mut opponent_puuids: Vec<String> = Vec::new();
        let mut participant_puuids: Vec<String> = Vec::new();
        let mut team_damage = 0_u32;
        let mut team_damage_taken = 0_u32;
        let mut team_gold = 0_u32;
        let mut team_kills = 0_u32;
        for player in &game.participants {
            let id = player.puuid.trim();
            if !id.is_empty() && !participant_puuids.iter().any(|seen| seen == id) {
                participant_puuids.push(id.to_owned());
                if player.team_id != team_id {
                    opponent_puuids.push(id.to_owned());
                }
            }
            if player.team_id == team_id {
                team_damage = team_damage.saturating_add(player.total_damage_dealt_to_champions);
                team_damage_taken = team_damage_taken.saturating_add(player.total_damage_taken);
                team_gold = team_gold.saturating_add(player.gold_earned);
                team_kills = team_kills.saturating_add(player.kills);
            }
        }
        let champion = if me.champion_name.trim().is_empty() {
            format!("英雄 {}", me.champion_id)
        } else {
            me.champion_name.clone()
        };
        matches.push(MatchSummary {
            game_id: game.game_id,
            champion_id: me.champion_id,
            champion,
            win: me.win,
            kills: me.kills,
            deaths: me.deaths,
            assists: me.assists,
            cs: me.cs(),
            duration_secs: game.game_duration,
            queue: queue_label(game.queue_id, &game.game_mode),
            created_ms: game.game_creation,
            opponent_puuids,
            participant_puuids,
            items: me.items(),
            damage: me.total_damage_dealt_to_champions,
            damage_taken: me.total_damage_taken,
            gold: me.gold_earned,
            team_damage,
            team_damage_taken,
            team_gold,
            spell1: me.spell1_id,
            spell2: me.spell2_id,
            champ_level: me.champ_level,
            largest_multi_kill: me.largest_multi_kill,
            team_kills,
        });
    }
    Ok(SgpHistory { matches, owner_name })
}

/// Parse GET /match-history-query/v1/products/lol/{sub}_{gameId}/SUMMARY.
pub fn parse_sgp_game_detail(body: &str, owner_puuid: &str) -> Result<MatchDetail, serde_json::Error> {
    let envelope: RawSgpEnvelope = serde_json::from_str(body)?;
    let game = envelope.json.unwrap_or_default();
    let owner = owner_puuid.trim();
    let players: Vec<MatchPlayer> = game
        .participants
        .iter()
        .map(|p| MatchPlayer {
            participant_id: p.participant_id,
            team_id: p.team_id,
            champion_id: p.champion_id,
            champion: if p.champion_name.trim().is_empty() {
                format!("英雄 {}", p.champion_id)
            } else {
                p.champion_name.clone()
            },
            name: p.display_name(),
            is_me: !owner.is_empty() && p.puuid.trim().eq_ignore_ascii_case(owner),
            puuid: p.puuid.trim().to_owned(),
            win: p.win,
            kills: p.kills,
            deaths: p.deaths,
            assists: p.assists,
            cs: p.cs(),
            level: p.champ_level,
            spell1: p.spell1_id,
            spell2: p.spell2_id,
            team_position: if p.team_position.trim().is_empty() {
                p.individual_position.trim().to_owned()
            } else {
                p.team_position.trim().to_owned()
            },
            items: p.items(),
            gold: p.gold_earned,
            damage: p.total_damage_dealt_to_champions,
            damage_taken: p.total_damage_taken,
            damage_physical: p.physical_damage_dealt_to_champions,
            damage_magic: p.magic_damage_dealt_to_champions,
            damage_true: p.true_damage_dealt_to_champions,
            vision_score: p.vision_score,
            largest_multi_kill: p.largest_multi_kill,
            augments: p.augments(),
            rank: None,
        })
        .collect();

    let mut teams: Vec<MatchTeam> = game
        .teams
        .iter()
        .map(|team| {
            let side: Vec<&RawSgpParticipant> =
                game.participants.iter().filter(|p| p.team_id == team.team_id).collect();
            let objectives = &team.objectives;
            MatchTeam {
                team_id: team.team_id,
                win: team.win,
                kills: side.iter().map(|p| p.kills).sum(),
                deaths: side.iter().map(|p| p.deaths).sum(),
                assists: side.iter().map(|p| p.assists).sum(),
                gold: side.iter().map(|p| p.gold_earned).sum(),
                damage: side.iter().map(|p| p.total_damage_dealt_to_champions).sum(),
                towers: objectives.tower.kills,
                dragons: objectives.dragon.kills,
                barons: objectives.baron.kills,
                inhibitors: objectives.inhibitor.kills,
                heralds: objectives.rift_herald.kills,
                first_blood: objectives.champion.first,
            }
        })
        .collect();
    if teams.is_empty() {
        let mut ids: Vec<u32> = players.iter().map(|p| p.team_id).collect();
        ids.sort_unstable();
        ids.dedup();
        for team_id in ids {
            let side: Vec<&MatchPlayer> = players.iter().filter(|p| p.team_id == team_id).collect();
            teams.push(MatchTeam {
                team_id,
                win: side.first().is_some_and(|p| p.win),
                kills: side.iter().map(|p| p.kills).sum(),
                deaths: side.iter().map(|p| p.deaths).sum(),
                assists: side.iter().map(|p| p.assists).sum(),
                gold: side.iter().map(|p| p.gold).sum(),
                damage: side.iter().map(|p| p.damage).sum(),
                ..Default::default()
            });
        }
    }
    teams.sort_by_key(|t| t.team_id);

    Ok(MatchDetail {
        game_id: game.game_id,
        queue: queue_label(game.queue_id, &game.game_mode),
        mode: game.game_mode,
        duration_secs: game.game_duration,
        created_ms: game.game_creation,
        players,
        teams,
        augment_catalog: HashMap::new(),
        item_catalog: HashMap::new(),
        spell_catalog: HashMap::new(),
        timeline: None,
    })
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawSgpQueue {
    #[serde(default)]
    queue_type: String,
    #[serde(default)]
    tier: Option<String>,
    #[serde(default)]
    rank: Option<String>,
    #[serde(default)]
    league_points: Option<u32>,
    #[serde(default)]
    wins: Option<u32>,
    #[serde(default)]
    losses: Option<u32>,
    #[serde(default)]
    provisional_games_remaining: Option<u32>,
    #[serde(default)]
    highest_tier: Option<String>,
    #[serde(default)]
    highest_rank: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawSgpRanked {
    #[serde(default)]
    queues: Vec<RawSgpQueue>,
}

/// Parse GET /leagues-ledge/v2/rankedStats/puuid/{puuid} into solo/flex entries.
pub fn parse_sgp_ranked(body: &str) -> Result<Vec<RankedEntry>, serde_json::Error> {
    let raw: RawSgpRanked = serde_json::from_str(body)?;
    let trim = |value: Option<String>| value.unwrap_or_default().trim().to_owned();
    let entries = RANKED_QUEUES
        .iter()
        .map(|key| match raw.queues.iter().find(|queue| queue.queue_type == *key) {
            Some(queue) => {
                let provisional = queue.provisional_games_remaining.unwrap_or(0);
                RankedEntry {
                    queue_key: (*key).to_owned(),
                    tier: trim(queue.tier.clone()),
                    division: trim(queue.rank.clone()),
                    league_points: queue.league_points.unwrap_or(0),
                    wins: queue.wins.unwrap_or(0),
                    losses: queue.losses.unwrap_or(0),
                    is_provisional: provisional > 0,
                    provisional_remaining: provisional,
                    highest_tier: trim(queue.highest_tier.clone()),
                    highest_division: trim(queue.highest_rank.clone()),
                }
            }
            None => RankedEntry { queue_key: (*key).to_owned(), ..Default::default() },
        })
        .collect();
    Ok(entries)
}

#[derive(Debug, Deserialize, Default)]
struct RawSgpTimelineJson {
    #[serde(default)]
    frames: Vec<TimelineFrame>,
}

#[derive(Debug, Deserialize, Default)]
struct RawSgpTimeline {
    #[serde(default)]
    json: RawSgpTimelineJson,
}

/// Parse GET …/{sub}_{gameId}/DETAILS into the shared timeline shape.
pub fn parse_sgp_timeline(body: &str) -> Result<MatchTimeline, serde_json::Error> {
    let raw: RawSgpTimeline = serde_json::from_str(body)?;
    Ok(MatchTimeline { frames: raw.json.frames })
}

// ---------------------------------------------------------------------------
// Cross-region search over SGP shards
// ---------------------------------------------------------------------------

/// How many alias hits a fuzzy lookup inspects at most, and how many players it returns.
const FUZZY_MAX_CHECK: usize = 200;
const FUZZY_MAX_RESULTS: usize = 24;

fn lookup_on_servers(
    sgp: &SgpClient,
    servers: &[&'static SgpServer],
    puuids: &[String],
) -> Result<Vec<(usize, Vec<SgpSummoner>)>, String> {
    if puuids.is_empty() || servers.is_empty() {
        return Ok(Vec::new());
    }
    let results: Vec<Result<Vec<SgpSummoner>, String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = servers
            .iter()
            .map(|server| {
                scope.spawn(move || {
                    sgp.summoners_by_puuids(server, puuids)
                        .map_err(|error| format!("{}: {error}", server.name))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap_or_else(|_| Err("SGP 查询线程异常".to_owned())))
            .collect()
    });
    let mut found = Vec::new();
    let mut last_error: Option<String> = None;
    for (index, result) in results.into_iter().enumerate() {
        match result {
            Ok(list) => {
                if !list.is_empty() {
                    found.push((index, list));
                }
            }
            Err(error) => {
                log::warn!("[查询] SGP 搜索失败（{}）：{error}", servers[index].name);
                last_error = Some(error);
            }
        }
    }
    if found.is_empty() {
        if let Some(error) = last_error {
            return Err(format!("SGP 查询失败：{error}"));
        }
    }
    Ok(found)
}

fn summoner_from_sgp(
    profile: &SgpSummoner,
    fallback_puuid: &str,
    game_name: String,
    tag_line: String,
    server: &SgpServer,
) -> Summoner {
    let puuid = if profile.puuid.trim().is_empty() {
        fallback_puuid.trim().to_owned()
    } else {
        profile.puuid.trim().to_owned()
    };
    let display_name = if game_name.trim().is_empty() && !puuid.is_empty() {
        format!("玩家 {}", puuid.chars().take(8).collect::<String>())
    } else {
        String::new()
    };
    Summoner {
        puuid,
        game_name: game_name.trim().to_owned(),
        tag_line: tag_line.trim().to_owned(),
        display_name,
        summoner_level: profile.level,
        profile_icon_id: profile.profile_icon_id,
        server: server.id.to_owned(),
    }
}

/// Search players on one shard or across all shards (\`servers\` may hold many).
/// Names come from the Riot Client alias lookup (fuzzy/exact) or nameset
/// lookup (PUUID); SGP supplies the shard membership, level and icon.
pub fn search_players(
    sgp: &SgpClient,
    input: &str,
    servers: &[&'static SgpServer],
) -> Result<Vec<Summoner>, String> {
    let parsed = parse_query(input)?;
    match parsed {
        ParsedQuery::Puuid(puuid) => {
            let found = lookup_on_servers(sgp, servers, std::slice::from_ref(&puuid))?;
            let mut hits: Vec<(&'static SgpServer, &SgpSummoner)> = Vec::new();
            for (server_index, list) in &found {
                for profile in list {
                    let matches = profile.puuid.trim().eq_ignore_ascii_case(puuid.trim());
                    if matches {
                        hits.push((servers[*server_index], profile));
                    }
                }
            }
            if hits.is_empty() {
                if servers.len() == 1 {
                    return Err(format!(
                        "未在{}找到该玩家，请确认 PUUID 与大区是否正确",
                        servers[0].name
                    ));
                }
                return Ok(Vec::new());
            }
            let names = puuid_names(&[puuid.clone()]);
            let players = hits
                .into_iter()
                .map(|(server, profile)| {
                    let key = profile.puuid.trim().to_ascii_lowercase();
                    let (game_name, tag_line) = names
                        .get(&key)
                        .cloned()
                        .map_or((String::new(), String::new()), |(name, tag)| (name, tag));
                    summoner_from_sgp(profile, &puuid, game_name, tag_line, server)
                })
                .collect();
            Ok(players)
        }
        ParsedQuery::Exact { name, tag } => {
            let info = rc::discover().ok_or_else(|| {
                "未能连接 Riot 客户端，暂时无法按名称搜索。请确认游戏客户端已启动；也可以粘贴 PUUID 查询。"
                    .to_owned()
            })?;
            let hits = rc::alias_lookup(&info, &name, Some(&tag))
                .map_err(|error| format!("Riot ID 查询失败：{error}"))?;
            if hits.is_empty() {
                return Ok(Vec::new());
            }
            let puuids = unique_puuids(hits.iter().map(|hit| hit.puuid.clone()));
            let found = lookup_on_servers(sgp, servers, &puuids)?;
            let mut by_puuid: HashMap<String, Vec<(usize, SgpSummoner)>> = HashMap::new();
            for (server_index, list) in found {
                for profile in list {
                    by_puuid
                        .entry(profile.puuid.trim().to_ascii_lowercase())
                        .or_default()
                        .push((server_index, profile));
                }
            }
            let mut players = Vec::new();
            for hit in &hits {
                if let Some(entries) = by_puuid.get(&hit.puuid.trim().to_ascii_lowercase()) {
                    for (server_index, profile) in entries {
                        players.push(summoner_from_sgp(
                            profile,
                            &hit.puuid,
                            hit.game_name.clone(),
                            hit.tag_line.clone(),
                            servers[*server_index],
                        ));
                        if players.len() >= 16 {
                            return Ok(players);
                        }
                    }
                }
            }
            Ok(players)
        }
        ParsedQuery::Fuzzy(name) => {
            let info = rc::discover().ok_or_else(|| {
                "未能连接 Riot 客户端，暂时无法按名称模糊搜索。请确认游戏客户端已启动；也可以输入 名称#标签 或粘贴 PUUID 查询。"
                    .to_owned()
            })?;
            let hits = rc::alias_lookup(&info, &name, None)
                .map_err(|error| format!("玩家名称查询失败：{error}"))?;
            if hits.is_empty() {
                return Ok(Vec::new());
            }
            let hits = &hits[..hits.len().min(FUZZY_MAX_CHECK)];
            let puuids = unique_puuids(hits.iter().map(|hit| hit.puuid.clone()));
            let found = lookup_on_servers(sgp, servers, &puuids)?;
            let mut by_puuid: HashMap<String, Vec<(usize, SgpSummoner)>> = HashMap::new();
            for (server_index, list) in found {
                for profile in list {
                    by_puuid
                        .entry(profile.puuid.trim().to_ascii_lowercase())
                        .or_default()
                        .push((server_index, profile));
                }
            }
            let mut players = Vec::new();
            for hit in hits {
                if let Some(entries) = by_puuid.get(&hit.puuid.trim().to_ascii_lowercase()) {
                    if let Some((server_index, profile)) = entries.iter().min_by_key(|(index, _)| *index) {
                        players.push(summoner_from_sgp(
                            profile,
                            &hit.puuid,
                            hit.game_name.clone(),
                            hit.tag_line.clone(),
                            servers[*server_index],
                        ));
                        if players.len() >= FUZZY_MAX_RESULTS {
                            break;
                        }
                    }
                }
            }
            Ok(players)
        }
    }
}

fn unique_puuids(puuids: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = Vec::new();
    for puuid in puuids {
        let trimmed = puuid.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !seen.iter().any(|existing: &String| existing.eq_ignore_ascii_case(trimmed)) {
            seen.push(trimmed.to_owned());
        }
    }
    seen
}

fn puuid_names(puuids: &[String]) -> HashMap<String, (String, String)> {
    let mut map = HashMap::new();
    if puuids.is_empty() {
        return map;
    }
    let Some(info) = rc::discover() else {
        return map;
    };
    match rc::nameset_lookup(&info, puuids) {
        Ok(hits) => {
            for hit in hits {
                if !hit.game_name.trim().is_empty() || !hit.tag_line.trim().is_empty() {
                    map.insert(hit.puuid.trim().to_ascii_lowercase(), (hit.game_name, hit.tag_line));
                }
            }
        }
        Err(error) => log::warn!("[查询] 读取玩家名称失败：{error}"),
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_platform_ids_to_shards() {
        assert_eq!(server_for_platform("NJ100").map(|s| s.id), Some("TENCENT_NJ100"));
        assert_eq!(server_for_platform("bgp2").map(|s| s.name), Some("峡谷之巅"));
        assert_eq!(server_for_platform("TENCENT_HN1").map(|s| s.name), Some("艾欧尼亚"));
        assert_eq!(server_for_platform("KR").map(|s| s.id), None);
        assert!(server_by_id("TENCENT_BGP2").is_some());
    }

    #[test]
    fn parses_history_summary_rows() {
        let body = r#"{
            "games": [
                {"json": {
                    "gameId": 9001, "gameCreation": 1700000000000, "gameDuration": 1830,
                    "gameMode": "KIWI", "queueId": 2400,
                    "participants": [
                        {"participantId": 1, "puuid": "other", "riotIdGameName": "A", "riotIdTagline": "1", "championId": 103, "championName": "Ahri", "teamId": 100, "win": false, "kills": 1, "deaths": 2, "assists": 3, "totalDamageDealtToChampions": 5000, "totalDamageTaken": 6000, "goldEarned": 7000},
                        {"participantId": 2, "puuid": "me", "riotIdGameName": "星籁", "riotIdTagline": "AIR", "championId": 147, "championName": "Seraphine", "teamId": 200, "win": true, "kills": 8, "deaths": 1, "assists": 12, "totalMinionsKilled": 30, "neutralMinionsKilled": 2, "totalDamageDealtToChampions": 15000, "totalDamageTaken": 9000, "goldEarned": 11000, "spell1Id": 4, "spell2Id": 14, "champLevel": 16, "largestMultiKill": 3, "item0": 6655, "playerAugment1": 7},
                        {"participantId": 3, "puuid": "mate", "teamId": 200, "win": true, "kills": 4, "deaths": 2, "assists": 5, "totalDamageDealtToChampions": 8000, "totalDamageTaken": 7000, "goldEarned": 8000}
                    ]
                }, "metadata": {}},
                {"json": null}
            ]
        }"#;
        let history = parse_sgp_history(body, "me").unwrap();
        assert_eq!(history.matches.len(), 1);
        assert_eq!(history.owner_name, Some(("星籁".into(), "AIR".into())));
        let m = &history.matches[0];
        assert_eq!(m.champion, "Seraphine");
        assert_eq!(m.queue, "海克斯大乱斗");
        assert!(m.win);
        assert_eq!((m.kills, m.deaths, m.assists), (8, 1, 12));
        assert_eq!(m.cs, 32);
        assert_eq!(m.team_damage, 23000);
        assert_eq!(m.team_damage_taken, 16000);
        assert_eq!(m.team_gold, 19000);
        assert_eq!(m.team_kills, 12);
        assert_eq!(m.participant_puuids.len(), 3);
        assert_eq!(m.opponent_puuids, vec!["other".to_owned()]);
        assert_eq!(m.items[0], 6655);
        assert_eq!(m.spell1, 4);
        assert_eq!(m.champ_level, 16);
        assert_eq!(m.largest_multi_kill, 3);
    }

    #[test]
    fn parses_game_detail_with_teams_and_objectives() {
        let body = r#"{"json": {
            "gameId": 77, "gameCreation": 1700000000000, "gameDuration": 1200,
            "gameMode": "CLASSIC", "queueId": 420,
            "participants": [
                {"participantId": 1, "puuid": "me", "riotIdGameName": "星籁", "riotIdTagline": "AIR", "championId": 103, "championName": "Ahri", "teamId": 100, "win": true, "kills": 5, "deaths": 1, "assists": 4, "totalMinionsKilled": 120, "neutralMinionsKilled": 4, "goldEarned": 9000, "totalDamageDealtToChampions": 12000, "totalDamageTaken": 8000, "physicalDamageDealtToChampions": 1000, "magicDamageDealtToChampions": 10000, "trueDamageDealtToChampions": 1000, "visionScore": 15, "champLevel": 13, "spell1Id": 4, "spell2Id": 12, "item0": 1056, "item6": 3340, "largestMultiKill": 2},
                {"participantId": 6, "puuid": "foe", "riotIdGameName": "敌人", "riotIdTagline": "X", "championId": 58, "championName": "Renekton", "teamId": 200, "win": false, "kills": 2, "deaths": 5, "assists": 1, "goldEarned": 5000, "totalDamageDealtToChampions": 6000, "totalDamageTaken": 7000}
            ],
            "teams": [
                {"teamId": 100, "win": true, "objectives": {"baron": {"first": true, "kills": 1}, "champion": {"first": true, "kills": 5}, "dragon": {"first": true, "kills": 2}, "inhibitor": {"first": false, "kills": 1}, "riftHerald": {"first": true, "kills": 1}, "tower": {"first": true, "kills": 4}}},
                {"teamId": 200, "win": false, "objectives": {"tower": {"first": false, "kills": 1}}}
            ]
        }}"#;
        let detail = parse_sgp_game_detail(body, "me").unwrap();
        assert_eq!(detail.game_id, 77);
        assert_eq!(detail.queue, "单双排位");
        assert_eq!(detail.players.len(), 2);
        let me = detail.my_player().unwrap();
        assert!(me.is_me);
        assert_eq!(me.name, "星籁 #AIR");
        assert_eq!(me.cs, 124);
        assert_eq!(me.items[0], 1056);
        assert_eq!(me.items[6], 3340);
        assert_eq!(me.damage_physical, 1000);
        assert_eq!(me.damage_magic, 10000);
        assert_eq!(me.damage_true, 1000);
        assert_eq!(me.vision_score, 15);
        let blue = detail.team_by_id(100).unwrap();
        assert_eq!(blue.kills, 5);
        assert_eq!(blue.towers, 4);
        assert_eq!(blue.dragons, 2);
        assert_eq!(blue.barons, 1);
        assert_eq!(blue.heralds, 1);
        assert_eq!(blue.inhibitors, 1);
        assert!(blue.first_blood);
    }

    #[test]
    fn parses_ranked_queues() {
        let body = r#"{"queues": [
            {"queueType": "RANKED_SOLO_5x5", "tier": "MASTER", "rank": "I", "leaguePoints": 311, "wins": 92, "losses": 77, "provisionalGamesRemaining": 0, "highestTier": "MASTER", "highestRank": "I"},
            {"queueType": "RANKED_FLEX_SR", "tier": "DIAMOND", "rank": "II", "leaguePoints": 61, "wins": 10, "losses": 12, "highestTier": "GRANDMASTER", "highestRank": "I"}
        ]}"#;
        let entries = parse_sgp_ranked(body).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].queue_key, "RANKED_SOLO_5x5");
        assert_eq!(entries[0].tier, "MASTER");
        assert_eq!(entries[0].division, "I");
        assert_eq!(entries[0].league_points, 311);
        assert_eq!(entries[1].highest_tier, "GRANDMASTER");
        assert_eq!(entries[1].highest_division, "I");
    }

    #[test]
    fn parses_timeline_details_envelope() {
        let body = r#"{"json": {"gameId": 5, "frameInterval": 60000, "participants": [], "frames": [
            {"timestamp": 60000, "events": [{"type": "CHAMPION_KILL", "timestamp": 61000, "killerId": 1, "victimId": 6}], "participantFrames": {"1": {"participantId": 1, "level": 2, "currentGold": 100, "totalGold": 500, "xp": 300, "minionsKilled": 3, "jungleMinionsKilled": 0}}}
        ]}}"#;
        let timeline = parse_sgp_timeline(body).unwrap();
        assert_eq!(timeline.frames.len(), 1);
        assert_eq!(timeline.frames[0].events[0].kind, "CHAMPION_KILL");
        assert_eq!(timeline.frames[0].participant_frames.get("1").unwrap().level, 2);
    }
}
