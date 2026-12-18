//! Domain types and the mapping from LCU JSON into them.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::timeline::MatchTimeline;

/// `/lol-summoner/v1/current-summoner`, trimmed to what the shell shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Summoner {
    #[serde(default)]
    pub puuid: String,
    #[serde(default, rename = "gameName")]
    pub game_name: String,
    #[serde(default, rename = "tagLine")]
    pub tag_line: String,
    #[serde(default, rename = "displayName")]
    pub display_name: String,
    #[serde(default, rename = "summonerLevel")]
    pub summoner_level: u32,
    #[serde(default, rename = "profileIconId")]
    pub profile_icon_id: i64,
    /// SGP shard id when the player was resolved on one (`TENCENT_NJ100` …).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server: String,
}

impl Summoner {
    /// `gameName #tagLine` when Riot IDs exist, otherwise `displayName` (Tencent legacy names).
    pub fn display(&self) -> String {
        if !self.game_name.trim().is_empty() {
            if self.tag_line.trim().is_empty() {
                self.game_name.clone()
            } else {
                format!("{} #{}", self.game_name, self.tag_line)
            }
        } else if !self.display_name.trim().is_empty() {
            self.display_name.clone()
        } else {
            "未登录召唤师".to_owned()
        }
    }

    /// First character used by the gradient avatar placeholder.
    pub fn initial(&self) -> String {
        self.display().chars().find(|c| !c.is_whitespace()).map_or_else(|| "A".to_owned(), |c| c.to_uppercase().collect())
    }
}

/// One finished match reduced to the row the list draws.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MatchSummary {
    pub game_id: i64,
    /// Numeric champion id, used to look up the square icon.
    #[serde(default)]
    pub champion_id: u32,
    pub champion: String,
    pub win: bool,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub cs: u32,
    pub duration_secs: u32,
    pub queue: String,
    pub created_ms: i64,
    /// PUUIDs of the five players on the opposing team, for rank lookups.
    #[serde(default)]
    pub opponent_puuids: Vec<String>,
    /// PUUIDs of all participants in the match, for the match average rank.
    #[serde(default)]
    pub participant_puuids: Vec<String>,
    /// Our own participant's item0..item6 (slot 6 is the trinket); 0 = empty.
    #[serde(default)]
    pub items: [u32; 7],
    /// Damage dealt to champions by our participant.
    #[serde(default)]
    pub damage: u32,
    /// Damage taken by our participant.
    #[serde(default)]
    pub damage_taken: u32,
    /// Gold earned by our participant.
    #[serde(default)]
    pub gold: u32,
    /// Totals over our participant's team (five players), for share metrics.
    #[serde(default)]
    pub team_damage: u32,
    #[serde(default)]
    pub team_damage_taken: u32,
    #[serde(default)]
    pub team_gold: u32,
    /// Summoner spells worn by our participant.
    #[serde(default)]
    pub spell1: u32,
    #[serde(default)]
    pub spell2: u32,
    /// Champion level at game end.
    #[serde(default)]
    pub champ_level: u32,
    /// Largest multi kill (2 = 双杀 … 5 = 五杀).
    #[serde(default)]
    pub largest_multi_kill: u32,
    /// Total kills by our team (0 when the list payload omits teammates).
    #[serde(default)]
    pub team_kills: u32,
}

impl MatchSummary {
    /// (kills + assists) / deaths, deaths floored at 1.
    pub fn kda(&self) -> f32 {
        f32::from(u16::try_from(self.kills + self.assists).unwrap_or(u16::MAX)) / f32::from(self.deaths.max(1) as u16)
    }

    pub fn kda_text(&self) -> String {
        format!("{:.2}", self.kda())
    }

    pub fn score_text(&self) -> String {
        format!("{} / {} / {}", self.kills, self.deaths, self.assists)
    }

    pub fn duration_text(&self) -> String {
        let mins = self.duration_secs / 60;
        let secs = self.duration_secs % 60;
        format!("{mins}:{secs:02}")
    }

    pub fn champion_initial(&self) -> String {
        self.champion.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
    }

    pub fn is_remake(&self) -> bool {
        self.duration_secs > 0 && self.duration_secs < 300
    }

    pub fn cs_per_min(&self) -> f32 {
        if self.duration_secs < 60 {
            0.0
        } else {
            self.cs as f32 * 60.0 / self.duration_secs as f32
        }
    }

    pub fn multi_kill_label(&self) -> Option<&'static str> {
        match self.largest_multi_kill {
            5.. => Some("五杀"),
            4 => Some("四杀"),
            3 => Some("三杀"),
            2 => Some("双杀"),
            _ => None,
        }
    }

    pub fn kill_participation(&self) -> Option<f32> {
        if self.team_kills == 0 {
            None
        } else {
            Some(((self.kills + self.assists) as f32 * 100.0 / self.team_kills as f32).min(100.0))
        }
    }
}

/// Build a list-row summary from a full match detail. Used to surface a
/// just-finished game immediately from the end-of-game stats endpoint before
/// the client's match-history list catches up.
pub fn summary_from_detail(detail: &MatchDetail, owner_puuid: &str) -> Option<MatchSummary> {
    let me = detail
        .players
        .iter()
        .find(|p| !owner_puuid.trim().is_empty() && p.puuid.trim() == owner_puuid.trim())
        .or_else(|| detail.my_player())?;
    let team_id = me.team_id;
    let mut opponent_puuids: Vec<String> = Vec::new();
    let mut participant_puuids: Vec<String> = Vec::new();
    let mut team_damage = 0_u32;
    let mut team_damage_taken = 0_u32;
    let mut team_gold = 0_u32;
    let mut team_kills = 0_u32;
    for player in &detail.players {
        let puuid = player.puuid.trim();
        if !puuid.is_empty() && !participant_puuids.iter().any(|seen| seen == puuid) {
            participant_puuids.push(puuid.to_owned());
            if player.team_id != team_id {
                opponent_puuids.push(puuid.to_owned());
            }
        }
        if player.team_id == team_id {
            team_damage = team_damage.saturating_add(player.damage);
            team_damage_taken = team_damage_taken.saturating_add(player.damage_taken);
            team_gold = team_gold.saturating_add(player.gold);
            team_kills = team_kills.saturating_add(player.kills);
        }
    }
    Some(MatchSummary {
        game_id: detail.game_id,
        champion_id: me.champion_id,
        champion: me.champion.clone(),
        win: me.win,
        kills: me.kills,
        deaths: me.deaths,
        assists: me.assists,
        cs: me.cs,
        duration_secs: detail.duration_secs,
        queue: detail.queue.clone(),
        created_ms: detail.created_ms,
        opponent_puuids,
        participant_puuids,
        items: me.items,
        damage: me.damage,
        damage_taken: me.damage_taken,
        gold: me.gold,
        team_damage,
        team_damage_taken,
        team_gold,
        spell1: me.spell1,
        spell2: me.spell2,
        champ_level: me.level,
        largest_multi_kill: me.largest_multi_kill,
        team_kills,
    })
}

/// One participant of a detailed match record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MatchPlayer {
    pub participant_id: u32,
    /// 100 = blue side, 200 = red side.
    pub team_id: u32,
    pub champion_id: u32,
    pub champion: String,
    pub name: String,
    pub puuid: String,
    /// True for the summoner who owns this match history (not always the local user).
    pub is_me: bool,
    pub win: bool,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub cs: u32,
    /// Champion level at the end of the game.
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub spell1: u32,
    #[serde(default)]
    pub spell2: u32,
    /// item0..item6 (slot 6 is the trinket); 0 means the slot was empty.
    #[serde(default)]
    pub items: [u32; 7],
    #[serde(default)]
    pub gold: u32,
    /// Damage dealt to champions.
    #[serde(default)]
    pub damage: u32,
    #[serde(default)]
    pub damage_taken: u32,
    #[serde(default)]
    pub damage_physical: u32,
    #[serde(default)]
    pub damage_magic: u32,
    #[serde(default)]
    pub damage_true: u32,
    #[serde(default)]
    pub vision_score: u32,
    /// Largest multi kill of the game (2 = 双杀 … 5 = 五杀), 0/1 when none.
    #[serde(default)]
    pub largest_multi_kill: u32,
    /// 海克斯大乱斗 augment ids in pick order (`playerAugment1..6`, zeros dropped).
    #[serde(default)]
    pub augments: Vec<u32>,
    /// Lane position reported by the client (TOP / JUNGLE / MIDDLE / BOTTOM / UTILITY).
    #[serde(default)]
    pub team_position: String,
    /// Best-known rank of this player (solo queue preferred, otherwise flex).
    #[serde(default)]
    pub rank: Option<PlayerRank>,
}

impl MatchPlayer {
    /// Chinese lane label for the client's team position.
    pub fn position_label(&self) -> Option<&'static str> {
        match self.team_position.trim().to_ascii_uppercase().as_str() {
            "TOP" => Some("上单"),
            "JUNGLE" => Some("打野"),
            "MIDDLE" | "MID" => Some("中单"),
            "BOTTOM" | "BOT" => Some("下路"),
            "UTILITY" | "SUPPORT" => Some("辅助"),
            _ => None,
        }
    }

    pub fn kda(&self) -> f32 {
        let numerator = self.kills.saturating_add(self.assists);
        numerator as f32 / self.deaths.max(1) as f32
    }

    pub fn kda_text(&self) -> String {
        format!("{:.2}", self.kda())
    }

    pub fn score_text(&self) -> String {
        format!("{} / {} / {}", self.kills, self.deaths, self.assists)
    }

    pub fn champion_initial(&self) -> String {
        self.champion.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
    }

    /// 双杀 / 三杀 / 四杀 / 五杀 for the best multi kill, None below a double kill.
    pub fn multi_kill_label(&self) -> Option<&'static str> {
        match self.largest_multi_kill {
            5.. => Some("五杀"),
            4 => Some("四杀"),
            3 => Some("三杀"),
            2 => Some("双杀"),
            _ => None,
        }
    }

    /// Kill participation in percent (0..=100) given the team's total kills.
    pub fn kill_participation(&self, team_kills: u32) -> f32 {
        if team_kills == 0 {
            0.0
        } else {
            (self.kills + self.assists) as f32 * 100.0 / team_kills as f32
        }
    }
}

/// One side of a finished game, used by the scoreboard header.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MatchTeam {
    pub team_id: u32,
    pub win: bool,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub gold: u32,
    pub damage: u32,
    pub towers: u32,
    pub dragons: u32,
    pub barons: u32,
    pub inhibitors: u32,
    pub heralds: u32,
    pub first_blood: bool,
}

/// One 海克斯大乱斗 augment from the client's cherry-augments catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AugmentInfo {
    pub id: u32,
    /// Localized name (`nameTRA` from the client catalog).
    pub name: String,
    /// `kPrismatic` / `kGold` / `kSilver`.
    #[serde(default)]
    pub rarity: String,
    /// LCU asset path of the small square icon.
    #[serde(default)]
    pub icon_path: String,
    /// Localized effect description shown in the hover tooltip.
    #[serde(default)]
    pub description: String,
}

impl AugmentInfo {
    /// 棱彩 / 黄金 / 白银 for the rarity.
    pub fn rarity_label(&self) -> &'static str {
        match self.rarity.as_str() {
            "kPrismatic" => "棱彩",
            "kGold" => "黄金",
            "kSilver" => "白银",
            _ => "",
        }
    }
}

/// One item from the client's localized item catalog, attached to a match
/// detail so hovering an item icon can explain it without another request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ItemInfo {
    pub id: u32,
    pub name: String,
    /// Plain-text description (game markup stripped).
    pub description: String,
    #[serde(default)]
    pub price_total: u32,
    #[serde(default)]
    pub icon_path: String,
}

/// One summoner spell from the localized spell catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SpellInfo {
    pub id: u32,
    pub name: String,
    /// Plain-text description (game markup stripped).
    pub description: String,
    #[serde(default)]
    pub cooldown: u32,
    #[serde(default)]
    pub icon_path: String,
}

/// Full scoreboard for one finished game (GET /lol-match-history/v1/games/{gameId}).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchDetail {
    pub game_id: i64,
    pub queue: String,
    pub mode: String,
    pub duration_secs: u32,
    pub created_ms: i64,
    pub players: Vec<MatchPlayer>,
    /// Both sides (blue 100 and red 200), normally in winning-first order.
    pub teams: Vec<MatchTeam>,
    /// Augment metadata for every augment id used by the players in this match.
    #[serde(default)]
    pub augment_catalog: HashMap<u32, AugmentInfo>,
    /// Item metadata for the item ids worn by players in this match.
    #[serde(default)]
    pub item_catalog: HashMap<u32, ItemInfo>,
    /// Summoner spell metadata for the spell ids used in this match.
    #[serde(default)]
    pub spell_catalog: HashMap<u32, SpellInfo>,
    /// Minute-by-minute timeline when the client (or demo data) provides one.
    #[serde(default)]
    pub timeline: Option<MatchTimeline>,
}

impl MatchDetail {
    pub fn my_player(&self) -> Option<&MatchPlayer> {
        self.players.iter().find(|p| p.is_me).or_else(|| self.players.first())
    }

    pub fn win(&self) -> bool {
        self.my_player().is_some_and(|p| p.win)
    }

    /// Players on the winning side first, then the losing side; within a team
    /// the owner of the history is listed first.
    pub fn team(&self, winning: bool) -> Vec<&MatchPlayer> {
        let mut players: Vec<&MatchPlayer> = self.players.iter().filter(|p| p.win == winning).collect();
        players.sort_by_key(|p| (!p.is_me, u8::from(p.team_id != 100), p.participant_id));
        players
    }

    /// Players of one team, with the history owner first.
    pub fn players_of(&self, team_id: u32) -> Vec<&MatchPlayer> {
        let mut players: Vec<&MatchPlayer> = self.players.iter().filter(|p| p.team_id == team_id).collect();
        players.sort_by_key(|p| (!p.is_me, p.participant_id));
        players
    }

    /// Both teams, winner first.
    pub fn ordered_teams(&self) -> Vec<&MatchTeam> {
        let mut teams: Vec<&MatchTeam> = self.teams.iter().collect();
        teams.sort_by_key(|t| (u8::from(!t.win), t.team_id));
        teams
    }

    pub fn team_by_id(&self, team_id: u32) -> Option<&MatchTeam> {
        self.teams.iter().find(|t| t.team_id == team_id)
    }
}

/// Client replay metadata: GET /lol-replays/v1/metadata/{gameId}.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReplayMetadata {
    #[serde(default)]
    pub game_id: i64,
    /// checking | found | download | downloading | watch | incompatible
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub download_progress: Option<serde_json::Value>,
}

impl ReplayMetadata {
    pub fn is_downloaded(&self) -> bool {
        self.state == "watch"
    }

    pub fn is_incompatible(&self) -> bool {
        self.state == "incompatible"
    }

    pub fn is_downloading(&self) -> bool {
        matches!(self.state.as_str(), "downloading" | "checking")
    }

    pub fn can_start_download(&self) -> bool {
        matches!(self.state.as_str(), "download" | "found" | "checking")
    }
}

/// Recent form of one player in the champion-select lobby.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Teammate {
    /// LCU cell id inside the champion-select session (used to sync picks).
    pub cell_id: i64,
    /// PUUID of the player, used to open their full profile page.
    #[serde(default)]
    pub puuid: String,
    pub name: String,
    pub is_self: bool,
    pub position: String,
    pub champion_id: i64,
    /// Up to 5 most recent games used to compute the summary below.
    pub matches: Vec<MatchSummary>,
}

impl Teammate {
    pub fn wins(&self) -> usize {
        self.matches.iter().filter(|m| m.win).count()
    }

    pub fn win_rate(&self) -> f32 {
        if self.matches.is_empty() {
            0.0
        } else {
            self.wins() as f32 * 100.0 / self.matches.len() as f32
        }
    }

    pub fn avg_kda(&self) -> f32 {
        if self.matches.is_empty() {
            0.0
        } else {
            self.matches.iter().map(MatchSummary::kda).sum::<f32>() / self.matches.len() as f32
        }
    }
}

/// One participant of the current lobby / champion select / running game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LivePlayer {
    #[serde(default)]
    pub puuid: String,
    #[serde(default)]
    pub summoner_id: i64,
    /// Display name (“名称 #标签” when known). Empty until the profile lookup fills it.
    #[serde(default)]
    pub name: String,
    /// Chinese position label ("上单", "打野"…) or empty for ARAM / unknown.
    #[serde(default)]
    pub position: String,
    #[serde(default)]
    pub champion_id: i64,
    #[serde(default)]
    pub champion_name: String,
    #[serde(default)]
    pub is_self: bool,
    #[serde(default)]
    pub is_enemy: bool,
    /// True when the client hides this opponent (champion select).
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub profile_icon_id: i64,
    #[serde(default)]
    pub level: u32,
    /// Primary ranked queue entries (solo + flex).
    #[serde(default)]
    pub ranked: Vec<RankedEntry>,
    /// Up to 10 most recent finished games used for the form summary.
    #[serde(default)]
    pub matches: Vec<MatchSummary>,
}

impl LivePlayer {
    pub fn wins(&self) -> usize {
        self.matches.iter().filter(|m| m.win).count()
    }

    pub fn win_rate(&self) -> f32 {
        if self.matches.is_empty() {
            0.0
        } else {
            self.wins() as f32 * 100.0 / self.matches.len() as f32
        }
    }

    pub fn avg_kda(&self) -> f32 {
        if self.matches.is_empty() {
            0.0
        } else {
            self.matches.iter().map(MatchSummary::kda).sum::<f32>() / self.matches.len() as f32
        }
    }

    /// Most frequently played champions in the last 10 games: (champion id, name, games).
    pub fn top_champions(&self, limit: usize) -> Vec<(u32, String, usize)> {
        let mut counts: Vec<(u32, String, usize)> = Vec::new();
        for m in self.matches.iter().take(10) {
            if m.champion_id == 0 {
                continue;
            }
            if let Some(entry) = counts.iter_mut().find(|(id, _, _)| *id == m.champion_id) {
                entry.2 += 1;
                if entry.1.trim().is_empty() && !m.champion.trim().is_empty() {
                    entry.1 = m.champion.clone();
                }
            } else {
                counts.push((m.champion_id, m.champion.clone(), 1));
            }
        }
        counts.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        counts.truncate(limit);
        counts
    }

    /// The ranked entry worth showing: solo queue when placed, otherwise flex.
    pub fn primary_rank(&self) -> Option<&RankedEntry> {
        self.ranked
            .iter()
            .find(|entry| entry.queue_key == "RANKED_SOLO_5x5" && entry.is_ranked())
            .or_else(|| self.ranked.iter().find(|entry| entry.is_ranked()))
    }

    /// “翡翠 I · 85 胜点” or “未定级”.
    pub fn rank_summary(&self) -> String {
        match self.primary_rank() {
            Some(entry) => format!("{} · {} 胜点", entry.rank_name(), entry.league_points),
            None => "未定级".to_owned(),
        }
    }

    /// Name to show; falls back to a placeholder while hidden / unresolved.
    pub fn display_name(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }
        if self.hidden {
            "对手".to_owned()
        } else if self.summoner_id > 0 {
            format!("玩家 {}", self.summoner_id)
        } else {
            "未知玩家".to_owned()
        }
    }

    pub fn champion_initial(&self) -> String {
        if !self.champion_name.trim().is_empty() {
            return self.champion_name.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());
        }
        if self.champion_id > 0 {
            return "英".to_owned();
        }
        "?".to_owned()
    }
}

/// Current match context: the lobby party, champion-select line-ups or the
/// ten players of a running game, each with their recent form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LiveGameInfo {
    /// "Lobby", "ChampSelect" or "InProgress".
    pub kind: String,
    /// Chinese queue label ("极地大乱斗", "单双排位"…).
    #[serde(default)]
    pub queue: String,
    #[serde(default)]
    pub game_mode: String,
    /// Extra context line (e.g. "房间内 3 人").
    #[serde(default)]
    pub note: String,
    pub my_team: Vec<LivePlayer>,
    #[serde(default)]
    pub enemy_team: Vec<LivePlayer>,
    /// True while the client hides the opposing line-up (champion select).
    #[serde(default)]
    pub enemy_hidden: bool,
}

impl LiveGameInfo {
    pub fn has_enemy(&self) -> bool {
        !self.enemy_hidden && !self.enemy_team.is_empty()
    }
}

/// Read-only champion-select overview: my team with each player's recent form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChampSelectInfo {
    pub teammates: Vec<Teammate>,
}

impl ChampSelectInfo {
    /// Patch picks / positions from the newer lightweight session so the roster
    /// stays current without refetching every player's match history.
    pub fn sync_from_live(&mut self, live: &ChampSelectLive) {
        for slot in &live.my_team {
            if let Some(teammate) = self.teammates.iter_mut().find(|t| t.cell_id == slot.cell_id) {
                teammate.champion_id = slot.champion_id;
                teammate.position = slot.position.clone();
                teammate.is_self = slot.is_self;
            }
        }
        self.teammates.sort_by_key(|t| !t.is_self);
    }
}

/// One champion sitting on the ARAM-style bench.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BenchChampion {
    pub champion_id: i64,
    pub is_priority: bool,
}

/// One member of my team from the live champion-select session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChampSelectSlot {
    pub cell_id: i64,
    pub summoner_id: i64,
    /// PUUID of the player when the client exposes it (absent when hidden).
    #[serde(default)]
    pub puuid: String,
    pub champion_id: i64,
    pub selected_skin_id: i64,
    /// Chinese position label ("上单", "打野"…) or empty.
    pub position: String,
    pub is_self: bool,
}

/// One unlocked, selectable skin (or chroma) during champion select.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SkinOption {
    pub id: i64,
    pub name: String,
    /// Chroma belonging to a parent skin.
    pub is_child: bool,
    pub is_base: bool,
    /// LCU asset path used for the tile preview.
    pub preview_path: String,
}

/// One selectable champion offered in the subset-pick screen (选用阶段).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChampionChoice {
    pub champion_id: i64,
    pub name: String,
}

/// Lightweight live champion-select state for the side mini window: bench,
/// reroll budget, timer phase and the unlocked skins of the current champion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChampSelectLive {
    pub local_cell_id: i64,
    pub my_team: Vec<ChampSelectSlot>,
    pub current_champion_id: i64,
    pub current_champion_name: String,
    pub bench: Vec<BenchChampion>,
    pub bench_enabled: bool,
    pub allow_subset_champion_picks: bool,
    pub allow_rerolling: bool,
    pub rerolls_remaining: u32,
    pub timer_phase: String,
    pub is_spectating: bool,
    pub allow_skin_selection: bool,
    pub selected_skin_id: i64,
    pub skins: Vec<SkinOption>,
    /// Champions offered by the subset-pick screen (海克斯大乱斗 选用阶段).
    pub subset_champions: Vec<ChampionChoice>,
    /// My pending pick action id; 0 when I have nothing to pick.
    pub pick_action_id: i64,
    pub pickable_champion_ids: Vec<i64>,
}

impl ChampSelectLive {
    /// Mirrors the client's own rule: the bench is only usable while the
    /// session allows swapping (finalization, or ban/pick in bench modes).
    pub fn can_use_bench(&self) -> bool {
        if !self.bench_enabled {
            return false;
        }
        match self.timer_phase.as_str() {
            "FINALIZATION" => true,
            "BAN_PICK" => self.allow_subset_champion_picks,
            _ => false,
        }
    }

    /// True while the subset-pick screen is offered (海克斯大乱斗 选用阶段):
    /// no champion yet, a pending pick action for me and an offered list.
    pub fn picking_subset(&self) -> bool {
        self.current_champion_id <= 0
            && self.timer_phase == "BAN_PICK"
            && self.pick_action_id > 0
            && !self.subset_champions.is_empty()
    }

    /// True when this offered champion can be picked (and locked) right now.
    pub fn can_pick(&self, champion_id: i64) -> bool {
        champion_id > 0
            && self.picking_subset()
            && self.subset_champions.iter().any(|choice| choice.champion_id == champion_id)
    }

    /// True when clicking this bench champion would actually swap to it.
    pub fn can_swap(&self, champion_id: i64) -> bool {
        champion_id > 0
            && champion_id != self.current_champion_id
            && self.can_use_bench()
            && (self.pickable_champion_ids.is_empty() || self.pickable_champion_ids.contains(&champion_id))
    }

    /// Reroll button is offered while rerolls remain (or the legacy finalization case).
    pub fn show_reroll(&self) -> bool {
        self.rerolls_remaining > 0
            || (self.allow_rerolling && self.timer_phase == "FINALIZATION" && !self.allow_subset_champion_picks)
    }

    pub fn can_reroll(&self) -> bool {
        self.rerolls_remaining > 0
    }

    /// Chinese label for the LCU timer phase.
    pub fn phase_label(&self) -> &'static str {
        match self.timer_phase.as_str() {
            "PLANNING" => "预选阶段",
            "BAN_PICK" => "选用阶段",
            "FINALIZATION" => "最终确认",
            "GAME_STARTING" => "即将开始",
            _ => "",
        }
    }
}

/// One selectable reward inside a claimable grant or mission.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ClaimOption {
    /// Reward id for grants, reward group for missions.
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub quantity: u32,
    /// LCU asset path of the reward icon (empty when unavailable).
    #[serde(default)]
    pub icon_path: String,
}

/// One claimable item shown by the claim tools page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ClaimableReward {
    /// "event" (event hub / pass), "mission" (SELECT_REWARDS) or "grant" (PENDING_SELECTION).
    pub kind: String,
    pub id: String,
    /// Reward group id sent with a grant selection.
    #[serde(default)]
    pub group_id: String,
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub max_selections: u32,
    #[serde(default)]
    pub options: Vec<ClaimOption>,
    /// Fallback row icon (event icon or the first option's icon).
    #[serde(default)]
    pub icon_path: String,
    /// Event hub unclaimed count (0 for missions and grants).
    #[serde(default)]
    pub unclaimed: u32,
}

impl ClaimableReward {
    /// Options the one-click claim picks: every option when they fit within
    /// the allowed selection count, otherwise the first `max_selections`.
    pub fn chosen_options(&self) -> Vec<&ClaimOption> {
        let limit = usize::try_from(self.max_selections.max(1)).unwrap_or(usize::MAX);
        self.options.iter().take(limit).collect()
    }

    /// `title · reward1 / reward2` used in the claim result feedback.
    pub fn summary(&self) -> String {
        let labels: Vec<&str> = self.chosen_options().iter().map(|option| option.label.as_str()).collect();
        if labels.is_empty() {
            self.title.clone()
        } else {
            format!("{}（{}）", self.title, labels.join("、"))
        }
    }
}

/// Everything the claim tools page can claim right now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ClaimOverview {
    pub items: Vec<ClaimableReward>,
}

impl ClaimOverview {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn count(&self, kind: &str) -> usize {
        self.items.iter().filter(|item| item.kind == kind).count()
    }
}

/// Result of a one-click claim run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ClaimOutcome {
    pub claimed: Vec<String>,
    pub failures: Vec<String>,
}

/// Ready check state from `GET /lol-matchmaking/v1/ready-check`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ReadyCheckInfo {
    pub state: String,
    /// "None" / "Accepted" / "Declined".
    pub player_response: String,
}

impl ReadyCheckInfo {
    pub fn accepted(&self) -> bool {
        self.player_response.eq_ignore_ascii_case("Accepted")
    }

    pub fn declined(&self) -> bool {
        self.player_response.eq_ignore_ascii_case("Declined")
    }
}

/// One eligible player in the post-game honor ballot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HonorCandidate {
    #[serde(default)]
    pub puuid: String,
    #[serde(default)]
    pub summoner_id: i64,
    #[serde(default)]
    pub bot_player: bool,
}

/// Votes available in the post-game honor ballot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HonorVotePool {
    #[serde(default)]
    pub votes: u32,
}

/// Post-game honor ballot: GET /lol-honor-v2/v1/ballot/.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HonorBallot {
    #[serde(default)]
    pub game_id: i64,
    #[serde(default)]
    pub eligible_allies: Vec<HonorCandidate>,
    #[serde(default)]
    pub eligible_opponents: Vec<HonorCandidate>,
    #[serde(default)]
    pub vote_pool: HonorVotePool,
}

/// Queue id → the short Chinese name shown beside a match.
pub fn queue_label(queue_id: u32, game_mode: &str) -> String {
    // Game mode decides first: Tencent's 海克斯大乱斗 runs in gameMode KIWI
    // (augments in playerAugment1..6) and is reported as queueId 2400 in match
    // history and 3270 for custom lobbies, while 极地大乱斗 is plain ARAM.
    let mode = game_mode.trim().to_ascii_uppercase();
    match mode.as_str() {
        "KIWI" => return "海克斯大乱斗".to_owned(),
        "ARAM" => return "极地大乱斗".to_owned(),
        _ => {}
    }
    let label = match queue_id {
        420 => "单双排位",
        440 => "灵活排位",
        450 => "极地大乱斗",
        2400 | 3270 => "海克斯大乱斗",
        430 => "匹配模式",
        400 => "普通模式",
        490 => "快速模式",
        900 => "无限火力",
        1700 => "斗魂竞技场",
        1020 => "克隆大作战",
        3140 => "训练模式",
        0 => "",
        _ => "",
    };
    if !label.is_empty() {
        return label.to_owned();
    }
    let fallback = match mode.as_str() {
        "CLASSIC" => "经典模式",
        "PRACTICETOOL" => "训练模式",
        "ARURF" | "URF" => "无限火力",
        "CHERRY" => "斗魂竞技场",
        "" => "对局",
        _ => "其他模式",
    };
    fallback.to_owned()
}

/// One ranked queue entry from `/lol-ranked/v1/current-ranked-stats` (`queueMap`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RankedEntry {
    /// LCU queue key, e.g. `RANKED_SOLO_5x5` / `RANKED_FLEX_SR`.
    pub queue_key: String,
    /// `EMERALD`, `DIAMOND`…; empty while unranked.
    pub tier: String,
    /// `I`..`IV`; `NA` or empty while unranked or in apex tiers.
    pub division: String,
    pub league_points: u32,
    pub wins: u32,
    pub losses: u32,
    pub is_provisional: bool,
    pub provisional_remaining: u32,
    pub highest_tier: String,
    pub highest_division: String,
}

impl RankedEntry {
    /// Short Chinese name of the queue this entry describes.
    pub fn queue_label(&self) -> &'static str {
        match self.queue_key.as_str() {
            "RANKED_SOLO_5x5" => "单双排位",
            "RANKED_FLEX_SR" => "灵活组排",
            _ => "排位",
        }
    }

    /// True once the queue has a real tier (not empty / NONE / UNRANKED).
    pub fn is_ranked(&self) -> bool {
        let tier = self.tier.trim();
        !tier.is_empty() && !tier.eq_ignore_ascii_case("NONE") && !tier.eq_ignore_ascii_case("UNRANKED")
    }

    /// "翡翠 I" / "超凡大师" / "未定级".
    pub fn rank_name(&self) -> String {
        if !self.is_ranked() {
            return "未定级".to_owned();
        }
        format_rank(&self.tier, &self.division).unwrap_or_else(|| "未定级".to_owned())
    }

    /// Best rank reached this season, or None while unranked.
    pub fn highest_name(&self) -> Option<String> {
        let tier = self.highest_tier.trim();
        if tier.is_empty() || tier.eq_ignore_ascii_case("NONE") || tier.eq_ignore_ascii_case("UNRANKED") {
            return None;
        }
        format_rank(tier, &self.highest_division)
    }

    pub fn games(&self) -> u32 {
        self.wins.saturating_add(self.losses)
    }

    /// Win rate in percent (0..=100); 0 for no games.
    pub fn win_rate(&self) -> f32 {
        let games = self.games();
        if games == 0 {
            0.0
        } else {
            self.wins as f32 * 100.0 / games as f32
        }
    }
}

/// Compact rank snapshot used on match cards and scoreboard rows, plus the
/// match-level average rank.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlayerRank {
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub division: String,
    #[serde(default)]
    pub league_points: u32,
    /// Queue the rank was taken from (`RANKED_SOLO_5x5` / `RANKED_FLEX_SR`).
    #[serde(default)]
    pub queue: String,
}

impl PlayerRank {
    /// Picks the solo queue rank when available, then flex, then any ranked
    /// queue. Returns an empty (unranked) snapshot when nothing is ranked.
    pub fn from_entries(entries: &[RankedEntry]) -> Self {
        let pick = entries
            .iter()
            .find(|entry| entry.queue_key == "RANKED_SOLO_5x5" && entry.is_ranked())
            .or_else(|| entries.iter().find(|entry| entry.queue_key == "RANKED_FLEX_SR" && entry.is_ranked()))
            .or_else(|| entries.iter().find(|entry| entry.is_ranked()));
        match pick {
            Some(entry) => Self {
                tier: entry.tier.trim().to_ascii_uppercase(),
                division: entry.division.trim().to_ascii_uppercase(),
                league_points: entry.league_points,
                queue: entry.queue_key.clone(),
            },
            None => Self::default(),
        }
    }

    pub fn is_ranked(&self) -> bool {
        let tier = self.tier.trim();
        !tier.is_empty() && !tier.eq_ignore_ascii_case("NONE") && !tier.eq_ignore_ascii_case("UNRANKED")
    }

    /// "翡翠 II" / "超凡大师" / "未定级".
    pub fn label(&self) -> String {
        if !self.is_ranked() {
            return "未定级".to_owned();
        }
        let label = tier_label(&self.tier);
        let division = self.division.trim();
        if is_apex_tier(&self.tier) || division.is_empty() || division.eq_ignore_ascii_case("NA") {
            label.to_owned()
        } else {
            format!("{label} {division}")
        }
    }

    /// Continuous ladder score in division units (黑铁 IV = 0, 黑铁 III = 1 …
    /// 钻石 I = 27, 大师 = 28, 宗师 = 32, 王者 = 36) with league points as the
    /// fractional part. None when unranked.
    pub fn ladder_score(&self) -> Option<f32> {
        if !self.is_ranked() {
            return None;
        }
        let tier = self.tier.trim().to_ascii_uppercase();
        let tier_index = match tier.as_str() {
            "IRON" => 0,
            "BRONZE" => 1,
            "SILVER" => 2,
            "GOLD" => 3,
            "PLATINUM" => 4,
            "EMERALD" => 5,
            "DIAMOND" => 6,
            "MASTER" => 7,
            "GRANDMASTER" => 8,
            "CHALLENGER" => 9,
            _ => return None,
        };
        let base = if tier_index >= 7 {
            tier_index as f32 * 4.0
        } else {
            let offset = match self.division.trim().to_ascii_uppercase().as_str() {
                "I" => 3.0,
                "II" => 2.0,
                "III" => 1.0,
                "IV" => 0.0,
                _ => 0.0,
            };
            tier_index as f32 * 4.0 + offset
        };
        let lp_fraction = f32::from(self.league_points.min(100) as u16) / 100.0;
        Some(base + lp_fraction)
    }

    /// Maps a ladder score back to the nearest tier / division. The fractional
    /// part is kept as league points (e.g. 19.425 → 铂金 I 43 点), so averages
    /// (which live in ladder-score space) do not collapse to 0 LP.
    pub fn from_ladder_score(score: f32) -> Self {
        let clamped = score.max(0.0);
        let centi = (clamped * 100.0).round() as u32;
        let step = (centi / 100) as usize;
        let league_points = centi % 100;
        let (tier, division) = if clamped >= 36.0 {
            ("CHALLENGER", "")
        } else if clamped >= 32.0 {
            ("GRANDMASTER", "")
        } else if clamped >= 28.0 {
            ("MASTER", "")
        } else {
            const TIERS: [&str; 7] = ["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND"];
            const DIVISIONS: [&str; 4] = ["IV", "III", "II", "I"];
            (TIERS[(step / 4).min(TIERS.len() - 1)], DIVISIONS[step % 4])
        };
        Self {
            tier: tier.to_owned(),
            division: division.to_owned(),
            league_points,
            queue: String::new(),
        }
    }

    /// Averages the ranked entries; unranked / missing ranks are ignored. None
    /// when no input has a ranked standing.
    pub fn average<'a>(ranks: impl IntoIterator<Item = &'a PlayerRank>) -> Option<Self> {
        let mut sum = 0.0_f32;
        let mut count = 0_u32;
        for rank in ranks {
            if let Some(score) = rank.ladder_score() {
                sum += score;
                count += 1;
            }
        }
        if count == 0 {
            return None;
        }
        Some(Self::from_ladder_score(sum / count as f32))
    }
}

/// LCU tier enum → Chinese tier name.
pub fn tier_label(tier: &str) -> &'static str {
    match tier.trim().to_ascii_uppercase().as_str() {
        "IRON" => "黑铁",
        "BRONZE" => "青铜",
        "SILVER" => "白银",
        "GOLD" => "黄金",
        "PLATINUM" => "铂金",
        "EMERALD" => "翡翠",
        "DIAMOND" => "钻石",
        "MASTER" => "超凡大师",
        "GRANDMASTER" => "傲世宗师",
        "CHALLENGER" => "最强王者",
        _ => "未定级",
    }
}

/// Master and above have no roman division.
pub fn is_apex_tier(tier: &str) -> bool {
    matches!(
        tier.trim().to_ascii_uppercase().as_str(),
        "MASTER" | "GRANDMASTER" | "CHALLENGER"
    )
}

/// "翡翠 I" / "超凡大师"; None for an unknown/empty tier.
fn format_rank(tier: &str, division: &str) -> Option<String> {
    let label = tier_label(tier);
    if label == "未定级" {
        return None;
    }
    let division = division.trim();
    if is_apex_tier(tier) || division.is_empty() || division.eq_ignore_ascii_case("NA") {
        Some(label.to_owned())
    } else {
        Some(format!("{label} {division}"))
    }
}

/// The two queues the overview shows, in display order.
pub const RANKED_QUEUES: [&str; 2] = ["RANKED_SOLO_5x5", "RANKED_FLEX_SR"];

/// Unranked placeholders for both queues, used while the payload is missing.
pub fn unranked_queue_entries() -> Vec<RankedEntry> {
    RANKED_QUEUES
        .iter()
        .map(|key| RankedEntry { queue_key: (*key).to_owned(), ..Default::default() })
        .collect()
}

#[derive(Debug, Deserialize, Default)]
struct RawRankedStats {
    #[serde(default, rename = "queueMap")]
    queue_map: Option<HashMap<String, RawRankedQueue>>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawRankedQueue {
    #[serde(default)]
    tier: Option<String>,
    #[serde(default)]
    division: Option<String>,
    #[serde(default)]
    league_points: Option<u32>,
    #[serde(default)]
    wins: Option<u32>,
    #[serde(default)]
    losses: Option<u32>,
    #[serde(default)]
    is_provisional: Option<bool>,
    #[serde(default)]
    provisional_games_remaining: Option<u32>,
    #[serde(default)]
    highest_tier: Option<String>,
    #[serde(default)]
    highest_division: Option<String>,
}

/// Parse `/lol-ranked/v1/current-ranked-stats` into the solo and flex entries.
/// A missing queue is reported as unranked so the overview card still draws.
pub fn parse_ranked_stats(body: &str) -> Result<Vec<RankedEntry>, serde_json::Error> {
    let raw: RawRankedStats = serde_json::from_str(body)?;
    let queue_map = raw.queue_map.unwrap_or_default();
    let trim = |value: Option<String>| value.unwrap_or_default().trim().to_owned();
    let entries = RANKED_QUEUES
        .iter()
        .map(|key| match queue_map.get(*key) {
            Some(entry) => RankedEntry {
                queue_key: (*key).to_owned(),
                tier: trim(entry.tier.clone()),
                division: trim(entry.division.clone()),
                league_points: entry.league_points.unwrap_or_default(),
                wins: entry.wins.unwrap_or_default(),
                losses: entry.losses.unwrap_or_default(),
                is_provisional: entry.is_provisional.unwrap_or_default(),
                provisional_remaining: entry.provisional_games_remaining.unwrap_or_default(),
                highest_tier: trim(entry.highest_tier.clone()),
                highest_division: trim(entry.highest_division.clone()),
            },
            None => RankedEntry { queue_key: (*key).to_owned(), ..Default::default() },
        })
        .collect();
    Ok(entries)
}

/// LCU gameflow phase → Chinese label.
pub fn phase_label(phase: &str) -> &'static str {
    match phase {
        "None" => "空闲",
        "Lobby" => "房间",
        "Matchmaking" => "匹配中",
        "ReadyCheck" => "确认对局",
        "ChampSelect" => "英雄选择",
        "GameStart" => "即将进入对局",
        "InProgress" => "对局中",
        "Reconnect" => "重连中",
        "WaitingForStats" => "结算中",
        "PreEndOfGame" | "EndOfGame" => "结算完成",
        "TerminatedInError" => "对局异常结束",
        _ => "未知阶段",
    }
}

#[derive(Debug, Deserialize, Default)]
struct MatchHistoryPage {
    #[serde(default)]
    games: GamesBlock,
}

#[derive(Debug, Deserialize, Default)]
struct GamesBlock {
    #[serde(default)]
    games: Vec<RawGame>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawGame {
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
    participants: Vec<RawParticipant>,
    #[serde(default)]
    participant_identities: Vec<RawIdentity>,
    #[serde(default)]
    teams: Vec<RawTeam>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawParticipant {
    #[serde(default)]
    participant_id: u32,
    #[serde(default)]
    team_id: u32,
    #[serde(default)]
    champion_id: u32,
    #[serde(default)]
    champion_name: String,
    #[serde(default)]
    spell1_id: u32,
    #[serde(default)]
    spell2_id: u32,
    #[serde(default)]
    team_position: String,
    #[serde(default)]
    individual_position: String,
    #[serde(default)]
    stats: RawStats,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawStats {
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
    champ_level: u32,
    #[serde(default)]
    gold_earned: u32,
    #[serde(default)]
    total_damage_dealt_to_champions: u32,
    #[serde(default)]
    total_damage_taken: u32,
    #[serde(default)]
    physical_damage_dealt_to_champions: u32,
    #[serde(default)]
    magical_damage_dealt_to_champions: u32,
    #[serde(default)]
    true_damage_dealt_to_champions: u32,
    #[serde(default)]
    vision_score: u32,
    #[serde(default)]
    largest_multi_kill: u32,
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

/// Accepts a boolean or the legacy `"Win"` / `"Fail"` strings; missing or
/// unknown values mean false.
fn deserialize_flex_bool<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum BoolOrText {
        Bool(bool),
        Text(String),
    }
    Ok(match Option::<BoolOrText>::deserialize(deserializer)? {
        Some(BoolOrText::Bool(value)) => value,
        Some(BoolOrText::Text(text)) => matches!(text.trim().to_ascii_lowercase().as_str(), "win" | "true" | "1"),
        None => false,
    })
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawTeam {
    #[serde(default)]
    team_id: u32,
    /// The match list sends "Win" / "Fail" while /games/{id} sends a boolean.
    #[serde(default, deserialize_with = "deserialize_flex_bool")]
    win: bool,
    #[serde(default)]
    baron_kills: u32,
    #[serde(default)]
    dragon_kills: u32,
    #[serde(default)]
    tower_kills: u32,
    #[serde(default)]
    inhibitor_kills: u32,
    #[serde(default)]
    rift_herald_kills: u32,
    #[serde(default)]
    first_blood: bool,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawIdentity {
    #[serde(default)]
    participant_id: u32,
    #[serde(default)]
    player: RawPlayer,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawPlayer {
    #[serde(default)]
    puuid: String,
    #[serde(default)]
    game_name: String,
    #[serde(default)]
    tag_line: String,
    #[serde(default)]
    summoner_name: String,
    #[serde(default)]
    display_name: String,
}

impl RawPlayer {
    fn display(&self) -> String {
        if !self.game_name.trim().is_empty() {
            if self.tag_line.trim().is_empty() {
                self.game_name.clone()
            } else {
                format!("{} #{}", self.game_name, self.tag_line)
            }
        } else if !self.summoner_name.trim().is_empty() {
            self.summoner_name.clone()
        } else if !self.display_name.trim().is_empty() {
            self.display_name.clone()
        } else {
            String::new()
        }
    }
}

impl RawGame {
    /// Find our own participant by puuid, falling back to the first participant.
    fn into_summary(self, puuid: &str) -> Option<MatchSummary> {
        let participant_id = self
            .participant_identities
            .iter()
            .find(|identity| !puuid.is_empty() && identity.player.puuid == puuid)
            .map(|identity| identity.participant_id);
        let participant = participant_id
            .and_then(|id| self.participants.iter().find(|p| p.participant_id == id))
            .or_else(|| self.participants.first())?;
        let champion = if participant.champion_name.trim().is_empty() {
            format!("英雄 {}", participant.champion_id)
        } else {
            participant.champion_name.clone()
        };
        let mut participant_puuids: Vec<String> = Vec::new();
        let mut opponent_puuids: Vec<String> = Vec::new();
        for raw in &self.participants {
            let Some(identity) = self.participant_identities.iter().find(|i| i.participant_id == raw.participant_id) else {
                continue;
            };
            let player_puuid = identity.player.puuid.trim();
            if player_puuid.is_empty() || participant_puuids.iter().any(|id| id == player_puuid) {
                continue;
            }
            participant_puuids.push(player_puuid.to_owned());
            if raw.team_id != participant.team_id {
                opponent_puuids.push(player_puuid.to_owned());
            }
        }
        // The match list often carries only our own participant (Tencent sends
        // participants.len() == 1); team totals stay 0 in that case and are
        // filled later from match details for the share metrics.
        let team_id = participant.team_id;
        let team_members = self.participants.iter().filter(|p| p.team_id == team_id).count();
        let (team_damage, team_damage_taken, team_gold, team_kills) = if team_members >= 2 {
            let side = || self.participants.iter().filter(|p| p.team_id == team_id);
            (
                side().map(|p| p.stats.total_damage_dealt_to_champions).sum(),
                side().map(|p| p.stats.total_damage_taken).sum(),
                side().map(|p| p.stats.gold_earned).sum(),
                side().map(|p| p.stats.kills).sum(),
            )
        } else {
            (0, 0, 0, 0)
        };
        Some(MatchSummary {
            game_id: self.game_id,
            champion_id: participant.champion_id,
            champion,
            win: participant.stats.win,
            kills: participant.stats.kills,
            deaths: participant.stats.deaths,
            assists: participant.stats.assists,
            cs: participant.stats.total_minions_killed + participant.stats.neutral_minions_killed,
            duration_secs: self.game_duration,
            queue: queue_label(self.queue_id, &self.game_mode),
            created_ms: self.game_creation,
            opponent_puuids,
            participant_puuids,
            items: [
                participant.stats.item0,
                participant.stats.item1,
                participant.stats.item2,
                participant.stats.item3,
                participant.stats.item4,
                participant.stats.item5,
                participant.stats.item6,
            ],
            damage: participant.stats.total_damage_dealt_to_champions,
            damage_taken: participant.stats.total_damage_taken,
            gold: participant.stats.gold_earned,
            team_damage,
            team_damage_taken,
            team_gold,
            spell1: participant.spell1_id,
            spell2: participant.spell2_id,
            champ_level: participant.stats.champ_level,
            largest_multi_kill: participant.stats.largest_multi_kill,
            team_kills,
        })
    }
}

/// Parse a match-history response and map each game to our own participant.
pub fn parse_matches(body: &str, puuid: &str) -> Result<Vec<MatchSummary>, serde_json::Error> {
    let page: MatchHistoryPage = serde_json::from_str(body)?;
    Ok(page.games.games.into_iter().filter_map(|game| game.into_summary(puuid)).collect())
}

/// Parse the full scoreboard returned by /lol-match-history/v1/games/{gameId}.
///
/// Tencent payloads omit champion names and sometimes team blocks, so missing
/// team stats are summed from the participants instead.
pub fn parse_match_detail(body: &str, puuid: &str) -> Result<MatchDetail, serde_json::Error> {
    let game: RawGame = serde_json::from_str(body)?;
    let identities = &game.participant_identities;
    let players: Vec<MatchPlayer> = game
        .participants
        .iter()
        .map(|participant| {
            let identity = identities.iter().find(|i| i.participant_id == participant.participant_id);
            let (name, player_puuid) = identity.map_or_else(
                || (String::new(), String::new()),
                |i| (i.player.display(), i.player.puuid.clone()),
            );
            let champion = if participant.champion_name.trim().is_empty() {
                format!("英雄 {}", participant.champion_id)
            } else {
                participant.champion_name.clone()
            };
            let stats = &participant.stats;
            MatchPlayer {
                participant_id: participant.participant_id,
                team_id: participant.team_id,
                champion_id: participant.champion_id,
                champion,
                name: if name.is_empty() { format!("玩家 {}", participant.participant_id) } else { name },
                is_me: !puuid.is_empty() && player_puuid == puuid,
                puuid: player_puuid,
                win: stats.win,
                kills: stats.kills,
                deaths: stats.deaths,
                assists: stats.assists,
                cs: stats.total_minions_killed + stats.neutral_minions_killed,
                level: stats.champ_level,
                spell1: participant.spell1_id,
                spell2: participant.spell2_id,
                team_position: if participant.team_position.trim().is_empty() {
                    participant.individual_position.trim().to_owned()
                } else {
                    participant.team_position.trim().to_owned()
                },
                items: [
                    stats.item0, stats.item1, stats.item2, stats.item3, stats.item4, stats.item5, stats.item6,
                ],
                gold: stats.gold_earned,
                damage: stats.total_damage_dealt_to_champions,
                damage_taken: stats.total_damage_taken,
                damage_physical: stats.physical_damage_dealt_to_champions,
                damage_magic: stats.magical_damage_dealt_to_champions,
                damage_true: stats.true_damage_dealt_to_champions,
                vision_score: stats.vision_score,
                largest_multi_kill: stats.largest_multi_kill,
                augments: [
                    stats.player_augment1,
                    stats.player_augment2,
                    stats.player_augment3,
                    stats.player_augment4,
                    stats.player_augment5,
                    stats.player_augment6,
                ]
                .into_iter()
                .filter(|id| *id > 0)
                .collect(),
                rank: None,
            }
        })
        .collect();

    let mut teams: Vec<MatchTeam> = game
        .teams
        .iter()
        .map(|team| {
            let side: Vec<&MatchPlayer> = players.iter().filter(|p| p.team_id == team.team_id).collect();
            MatchTeam {
                team_id: team.team_id,
                win: team.win,
                kills: side.iter().map(|p| p.kills).sum(),
                deaths: side.iter().map(|p| p.deaths).sum(),
                assists: side.iter().map(|p| p.assists).sum(),
                gold: side.iter().map(|p| p.gold).sum(),
                damage: side.iter().map(|p| p.damage).sum(),
                towers: team.tower_kills,
                dragons: team.dragon_kills,
                barons: team.baron_kills,
                inhibitors: team.inhibitor_kills,
                heralds: team.rift_herald_kills,
                first_blood: team.first_blood,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_our_participant_by_puuid() {
        let body = r#"{
            "games": { "games": [{
                "gameId": 9001, "gameCreation": 1700000000000, "gameDuration": 1830,
                "gameMode": "CLASSIC", "queueId": 420,
                "participants": [
                    {"participantId": 1, "championId": 103, "championName": "Ahri", "stats": {"win": true, "kills": 3, "deaths": 9, "assists": 1}},
                    {"participantId": 7, "championId": 147, "championName": "Seraphine", "stats": {"win": false, "kills": 2, "deaths": 4, "assists": 12, "totalMinionsKilled": 30, "neutralMinionsKilled": 2}}
                ],
                "participantIdentities": [
                    {"participantId": 1, "player": {"puuid": "other"}},
                    {"participantId": 7, "player": {"puuid": "me"}}
                ]
            }]}
        }"#;
        let matches = parse_matches(body, "me").unwrap();
        assert_eq!(matches.len(), 1);
        let m = &matches[0];
        assert_eq!(m.champion, "Seraphine");
        assert!(!m.win);
        assert_eq!((m.kills, m.deaths, m.assists), (2, 4, 12));
        assert_eq!(m.cs, 32);
        assert_eq!(m.queue, "单双排位");
        assert_eq!(m.duration_text(), "30:30");
        assert!((m.kda() - 3.5).abs() < f32::EPSILON);
    }

    #[test]
    fn falls_back_to_first_participant_and_generic_champion() {
        let body = r#"{"games":{"games":[{"gameId":1,"gameDuration":60,"queueId":450,"participants":[{"participantId":3,"championId":99,"stats":{"win":true,"kills":1}}],"participantIdentities":[]}]}}"#;
        let matches = parse_matches(body, "me").unwrap();
        assert_eq!(matches[0].champion, "英雄 99");
        assert_eq!(matches[0].queue, "极地大乱斗");
    }

    #[test]
    fn summoner_display_prefers_riot_id() {
        let s = Summoner { game_name: "Seraphine".into(), tag_line: "AIR".into(), display_name: "ignored".into(), ..Default::default() };
        assert_eq!(s.display(), "Seraphine #AIR");
        assert_eq!(s.initial(), "S");
        let legacy = Summoner { display_name: "某召唤师".into(), ..Default::default() };
        assert_eq!(legacy.display(), "某召唤师");
    }

    #[test]
    fn parses_match_detail_with_teams_and_owner() {
        let body = r#"{
            "gameId": 9002, "gameCreation": 1700000000000, "gameDuration": 1600,
            "gameMode": "CLASSIC", "queueId": 420,
            "participants": [
                {"participantId": 1, "teamId": 100, "championName": "Ahri", "stats": {"win": true, "kills": 4, "deaths": 2, "assists": 8, "totalMinionsKilled": 100}},
                {"participantId": 2, "teamId": 100, "championName": "", "stats": {"win": true, "kills": 1, "deaths": 3, "assists": 5}},
                {"participantId": 6, "teamId": 200, "championName": "Lux", "stats": {"win": false, "kills": 2, "deaths": 6, "assists": 1}},
                {"participantId": 7, "teamId": 200, "championName": "Jinx", "stats": {"win": false, "kills": 0, "deaths": 4, "assists": 0}}
            ],
            "participantIdentities": [
                {"participantId": 1, "player": {"puuid": "ally-1", "gameName": "雾雨", "tagLine": "MOCK"}},
                {"participantId": 2, "player": {"puuid": "ally-2", "gameName": "晚风", "tagLine": "MOCK"}},
                {"participantId": 6, "player": {"puuid": "enemy-1", "summonerName": "夜行者"}},
                {"participantId": 7, "player": {"puuid": "me", "gameName": "星籁歌姬", "tagLine": "LIVE"}}
            ]
        }"#;
        let detail = parse_match_detail(body, "me").unwrap();
        assert_eq!(detail.game_id, 9002);
        assert_eq!(detail.players.len(), 4);
        assert_eq!(detail.my_player().map(|p| p.name.as_str()), Some("星籁歌姬 #LIVE"));
        // The owner's team lost, so the winning side comes from team 100.
        assert!(!detail.win());
        let winners = detail.team(true);
        assert_eq!(winners.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["雾雨 #MOCK", "晚风 #MOCK"]);
        let losers = detail.team(false);
        assert_eq!(losers.len(), 2);
        assert_eq!(losers[0].participant_id, 7);
        assert!(losers[0].is_me);
        assert_eq!(winners[1].champion, "英雄 0");
        let enemy = losers.iter().find(|p| p.puuid == "enemy-1").unwrap();
        assert_eq!(enemy.name, "夜行者");
        assert_eq!(enemy.team_id, 200);
    }

    #[test]
    fn parses_ranked_stats_for_solo_and_flex() {
        let body = r#"{
            "queueMap": {
                "JADE_RANKED_SOLO_5x5": {"tier": "SILVER", "division": "I", "leaguePoints": 74, "wins": 2, "losses": 0},
                "RANKED_SOLO_5x5": {"tier": "EMERALD", "division": "I", "leaguePoints": 85, "wins": 27, "losses": 20, "isProvisional": false, "provisionalGamesRemaining": 0, "highestTier": "DIAMOND", "highestDivision": "II"},
                "RANKED_FLEX_SR": {"tier": "", "division": "NA", "leaguePoints": 0, "wins": 0, "losses": 0, "isProvisional": true, "provisionalGamesRemaining": 5},
                "RANKED_TFT": {"tier": "GOLD", "division": "IV", "leaguePoints": 30, "wins": 3, "losses": 4}
            }
        }"#;
        let entries = parse_ranked_stats(body).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].queue_key, "RANKED_SOLO_5x5");
        assert_eq!(entries[0].queue_label(), "单双排位");
        assert_eq!(entries[0].rank_name(), "翡翠 I");
        assert_eq!(entries[0].league_points, 85);
        assert_eq!((entries[0].wins, entries[0].losses), (27, 20));
        assert!(!entries[0].is_provisional);
        assert_eq!(entries[0].highest_name().as_deref(), Some("钻石 II"));
        assert!((entries[0].win_rate() - 27.0 * 100.0 / 47.0).abs() < 0.01);
        assert_eq!(entries[1].queue_label(), "灵活组排");
        assert!(!entries[1].is_ranked());
        assert_eq!(entries[1].rank_name(), "未定级");
        assert_eq!(entries[1].highest_name(), None);
        assert!(entries[1].is_provisional);
        assert_eq!(entries[1].provisional_remaining, 5);
    }

    #[test]
    fn handles_missing_queues_and_apex_tiers() {
        let entries = parse_ranked_stats(r#"{"queueMap": {}}"#).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|e| !e.is_ranked() && e.rank_name() == "未定级"));
        assert_eq!(entries[0].highest_name(), None);

        let entries = parse_ranked_stats(
            r#"{"queueMap": {"RANKED_FLEX_SR": {"tier": "MASTER", "division": "I", "leaguePoints": 212, "wins": 10, "losses": 8, "highestTier": "GRANDMASTER", "highestDivision": "I"}}}"#,
        )
        .unwrap();
        assert_eq!(entries[1].rank_name(), "超凡大师");
        assert_eq!(entries[1].highest_name().as_deref(), Some("傲世宗师"));
        assert_eq!(entries[0].rank_name(), "未定级");
        assert_eq!(tier_label("CHALLENGER"), "最强王者");
        assert_eq!(tier_label("unknown"), "未定级");
        assert!(is_apex_tier("GRANDMASTER"));
        assert!(!is_apex_tier("DIAMOND"));
    }

    #[test]
    fn labels_tencent_queues() {
        assert_eq!(queue_label(2400, "KIWI"), "海克斯大乱斗");
        assert_eq!(queue_label(3270, "KIWI"), "海克斯大乱斗");
        assert_eq!(queue_label(3140, "PRACTICETOOL"), "训练模式");
        assert_eq!(queue_label(0, "KIWI"), "海克斯大乱斗");
        assert_eq!(queue_label(450, "ARAM"), "极地大乱斗");
        assert_eq!(queue_label(2400, "ARAM"), "极地大乱斗");
        assert_eq!(queue_label(0, "PRACTICETOOL"), "训练模式");
        assert_eq!(queue_label(420, "CLASSIC"), "单双排位");
        assert_eq!(queue_label(9999, "UNKNOWN_MODE"), "其他模式");
    }

    #[test]
    fn parses_extended_scoreboard_fields() {
        let body = r#"{
            "gameId": 9100, "gameCreation": 1700000000000, "gameDuration": 1800,
            "gameMode": "CLASSIC", "queueId": 420,
            "participants": [
                {"participantId": 1, "teamId": 100, "championId": 103, "spell1Id": 4, "spell2Id": 14,
                 "stats": {"win": true, "kills": 10, "deaths": 2, "assists": 8, "totalMinionsKilled": 200,
                    "neutralMinionsKilled": 10, "champLevel": 16, "goldEarned": 15000,
                    "totalDamageDealtToChampions": 32000, "totalDamageTaken": 18000,
                    "physicalDamageDealtToChampions": 1000, "magicalDamageDealtToChampions": 30000,
                    "trueDamageDealtToChampions": 1000, "visionScore": 24, "largestMultiKill": 4,
                    "item0": 6655, "item1": 3020, "item2": 0, "item3": 3089, "item4": 3135, "item5": 0, "item6": 3340}},
                {"participantId": 2, "teamId": 100, "championId": 412, "spell1Id": 4, "spell2Id": 3,
                 "stats": {"win": true, "kills": 2, "deaths": 5, "assists": 20, "champLevel": 13, "goldEarned": 9000, "totalDamageDealtToChampions": 8000}},
                {"participantId": 6, "teamId": 200, "championId": 238, "spell1Id": 4, "spell2Id": 14,
                 "stats": {"win": false, "kills": 6, "deaths": 7, "assists": 4, "champLevel": 15, "goldEarned": 12000, "totalDamageDealtToChampions": 21000}}
            ],
            "participantIdentities": [
                {"participantId": 1, "player": {"puuid": "target", "gameName": "查询对象", "tagLine": "Q"}},
                {"participantId": 2, "player": {"puuid": "ally", "gameName": "队友"}},
                {"participantId": 6, "player": {"puuid": "enemy", "gameName": "对手"}}
            ],
            "teams": [
                {"teamId": 100, "win": true, "baronKills": 1, "dragonKills": 3, "towerKills": 9, "inhibitorKills": 2, "riftHeraldKills": 2, "firstBlood": true},
                {"teamId": 200, "win": false, "baronKills": 0, "dragonKills": 1, "towerKills": 3, "inhibitorKills": 0, "riftHeraldKills": 0, "firstBlood": false}
            ]
        }"#;
        let detail = parse_match_detail(body, "target").unwrap();
        let owner = detail.my_player().unwrap();
        assert_eq!(owner.name, "查询对象 #Q");
        assert_eq!(owner.level, 16);
        assert_eq!((owner.spell1, owner.spell2), (4, 14));
        assert_eq!(owner.items, [6655, 3020, 0, 3089, 3135, 0, 3340]);
        assert_eq!(owner.gold, 15000);
        assert_eq!(owner.damage, 32000);
        assert_eq!(owner.damage_taken, 18000);
        assert_eq!(owner.damage_physical + owner.damage_magic + owner.damage_true, 32000);
        assert_eq!(owner.vision_score, 24);
        assert_eq!(owner.multi_kill_label(), Some("四杀"));
        assert_eq!(owner.kda_text(), "9.00");
        assert!((owner.kill_participation(12) - 150.0).abs() < 0.01);

        assert_eq!(detail.teams.len(), 2);
        let blue = detail.team_by_id(100).unwrap();
        assert!(blue.win);
        assert_eq!((blue.kills, blue.deaths, blue.assists), (12, 7, 28));
        assert_eq!(blue.gold, 24000);
        assert_eq!(blue.damage, 40000);
        assert_eq!((blue.towers, blue.dragons, blue.barons, blue.inhibitors, blue.heralds), (9, 3, 1, 2, 2));
        assert!(blue.first_blood);
        // Winner first in the scoreboard order.
        let ordered = detail.ordered_teams();
        assert_eq!(ordered[0].team_id, 100);
        assert_eq!(ordered[1].team_id, 200);
        assert_eq!(detail.players_of(100).len(), 2);
        assert_eq!(detail.players_of(100)[0].puuid, "target");
    }

    #[test]
    fn player_rank_prefers_solo_and_averages_ladder() {
        let solo = RankedEntry {
            queue_key: "RANKED_SOLO_5x5".into(),
            tier: "EMERALD".into(),
            division: "I".into(),
            league_points: 85,
            ..Default::default()
        };
        let flex = RankedEntry {
            queue_key: "RANKED_FLEX_SR".into(),
            tier: "GOLD".into(),
            division: "IV".into(),
            league_points: 12,
            ..Default::default()
        };
        let rank = PlayerRank::from_entries(&[flex.clone(), solo]);
        assert_eq!(rank.label(), "翡翠 I");
        assert_eq!(rank.queue, "RANKED_SOLO_5x5");
        assert!((rank.ladder_score().unwrap() - 23.85).abs() < 0.001);

        assert_eq!(PlayerRank::from_entries(&[flex]).label(), "黄金 IV");
        let unranked = PlayerRank::from_entries(&[]);
        assert!(!unranked.is_ranked());
        assert_eq!(unranked.label(), "未定级");
        assert!(unranked.ladder_score().is_none());

        // Emerald I (23.85) + Gold I (15.0) average 19.425 → floor 19 = 铂金 I;
        // unranked entries are ignored.
        let gold_one = PlayerRank::from_entries(&[RankedEntry {
            queue_key: "RANKED_SOLO_5x5".into(),
            tier: "GOLD".into(),
            division: "I".into(),
            league_points: 0,
            ..Default::default()
        }]);
        let avg = PlayerRank::average([&rank, &gold_one, &unranked]).unwrap();
        assert_eq!(avg.label(), "铂金 I");
        // The fractional ladder score survives as points: 19.425 → 42 / 43 点.
        assert!((42..=43).contains(&avg.league_points));
        assert!((42..=43).contains(&PlayerRank::from_ladder_score(19.425).league_points));
        assert!(PlayerRank::average([&unranked]).is_none());

        assert_eq!(PlayerRank::from_ladder_score(0.0).label(), "黑铁 IV");
        assert_eq!(PlayerRank::from_ladder_score(23.0).label(), "翡翠 I");
        assert_eq!(PlayerRank::from_ladder_score(28.4).label(), "超凡大师");
        assert_eq!(PlayerRank::from_ladder_score(33.0).label(), "傲世宗师");
        assert_eq!(PlayerRank::from_ladder_score(36.5).label(), "最强王者");
    }

    #[test]
    fn summary_from_detail_picks_owner_and_team_totals() {
        let make = |id: u32, team: u32, puuid: &str, kills: u32, deaths: u32, assists: u32, damage: u32, gold: u32| MatchPlayer {
            participant_id: id,
            team_id: team,
            champion_id: 99,
            champion: "拉克丝".into(),
            name: format!("p{id}"),
            puuid: puuid.into(),
            win: team == 100,
            kills,
            deaths,
            assists,
            cs: 10,
            level: 18,
            spell1: 4,
            spell2: 14,
            items: [6655, 0, 0, 0, 0, 0, 3340],
            gold,
            damage,
            damage_taken: 1000,
            largest_multi_kill: 2,
            ..Default::default()
        };
        let detail = MatchDetail {
            game_id: 123,
            queue: "海克斯大乱斗".into(),
            mode: "KIWI".into(),
            duration_secs: 900,
            created_ms: 1_700_000_000_000,
            players: vec![
                make(1, 100, "me", 9, 2, 10, 30_000, 12_000),
                make(2, 100, "ally", 3, 4, 15, 20_000, 11_000),
                make(6, 200, "foe", 5, 5, 5, 18_000, 10_000),
            ],
            teams: vec![],
            augment_catalog: HashMap::new(),
            item_catalog: HashMap::new(),
            spell_catalog: HashMap::new(),
            timeline: None,
        };
        let summary = summary_from_detail(&detail, "me").unwrap();
        assert_eq!(summary.game_id, 123);
        assert_eq!(summary.champion, "拉克丝");
        assert_eq!(summary.kills, 9);
        assert_eq!(summary.participant_puuids, ["me", "ally", "foe"]);
        assert_eq!(summary.opponent_puuids, ["foe"]);
        assert_eq!(summary.team_damage, 50_000);
        assert_eq!(summary.team_gold, 23_000);
        assert_eq!(summary.team_kills, 12);
        assert_eq!(summary.spell1, 4);
        assert_eq!(summary.items[0], 6655);
        assert_eq!(summary.queue, "海克斯大乱斗");
        // Unknown owner falls back to the first player instead of failing.
        assert!(summary_from_detail(&detail, "").is_some());
    }

    #[test]
    fn match_summary_keeps_opponent_and_participant_puuids() {
        let body = r#"{
            "games": { "games": [{
                "gameId": 9002, "gameCreation": 1700000000000, "gameDuration": 1800,
                "gameMode": "CLASSIC", "queueId": 420,
                "participants": [
                    {"participantId": 1, "teamId": 100, "championId": 103, "championName": "Ahri", "stats": {"win": true}},
                    {"participantId": 2, "teamId": 100, "championId": 64, "championName": "LeeSin", "stats": {"win": true}},
                    {"participantId": 6, "teamId": 200, "championId": 238, "championName": "Zed", "stats": {"win": false}},
                    {"participantId": 7, "teamId": 200, "championId": 22, "championName": "Ashe", "stats": {"win": false}}
                ],
                "participantIdentities": [
                    {"participantId": 1, "player": {"puuid": "me", "gameName": "星籁歌姬", "tagLine": "AIR"}},
                    {"participantId": 2, "player": {"puuid": "ally", "gameName": "雾雨", "tagLine": "2871"}},
                    {"participantId": 6, "player": {"puuid": "enemy-a", "gameName": "夜行者", "tagLine": "9001"}},
                    {"participantId": 7, "player": {"puuid": "enemy-b", "gameName": "剑意", "tagLine": "9002"}}
                ]
            }]}
        }"#;
        let matches = parse_matches(body, "me").unwrap();
        assert_eq!(matches.len(), 1);
        let m = &matches[0];
        let participants: Vec<&str> = m.participant_puuids.iter().map(String::as_str).collect();
        let opponents: Vec<&str> = m.opponent_puuids.iter().map(String::as_str).collect();
        assert_eq!(participants, ["me", "ally", "enemy-a", "enemy-b"]);
        assert_eq!(opponents, ["enemy-a", "enemy-b"]);
    }

    #[test]
    fn match_history_tolerates_legacy_team_win_strings() {
        // The match list sends teams[].win as "Win" / "Fail" while /games/{id} sends
        // booleans; both shapes must leave the match list parseable.
        let body = r#"{
            "games": { "games": [{
                "gameId": 7001, "gameCreation": 1700000000000, "gameDuration": 1700,
                "gameMode": "KIWI", "queueId": 2400,
                "participants": [
                    {"participantId": 1, "teamId": 100, "championId": 103, "championName": "Ahri", "spell1Id": 4, "spell2Id": 14,
                     "stats": {"win": true, "kills": 8, "deaths": 4, "assists": 12, "totalMinionsKilled": 30, "neutralMinionsKilled": 0, "champLevel": 16}}
                ],
                "participantIdentities": [{"participantId": 1, "player": {"puuid": "target", "gameName": "查询对象", "tagLine": "Q"}}],
                "teams": [
                    {"teamId": 100, "win": "Win"},
                    {"teamId": 200, "win": "Fail"}
                ]
            }]}
        }"#;
        let matches = parse_matches(body, "target").unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].game_id, 7001);
        assert_eq!(matches[0].queue, "海克斯大乱斗");
        assert!(matches[0].win);
        assert_eq!(matches[0].kills, 8);

        // Missing / unknown team blocks must not break either parser.
        let no_teams = r#"{"games":{"games":[{"gameId":7002,"gameCreation":1,"gameDuration":60,"gameMode":"KIWI","queueId":2400,"participants":[{"participantId":1,"championId":103,"stats":{"win":false}}]}]}}"#;
        assert_eq!(parse_matches(no_teams, "target").unwrap().len(), 1);
        let detail = parse_match_detail(
            r#"{"gameId":7002,"gameCreation":1,"gameDuration":60,"gameMode":"KIWI","queueId":2400,"participants":[{"participantId":1,"teamId":100,"championId":103,"stats":{"win":true}}]}"#,
            "target",
        )
        .unwrap();
        assert_eq!(detail.teams.len(), 1);
        assert_eq!(detail.teams[0].team_id, 100);
        assert!(detail.teams[0].win);
    }

    #[test]
    fn champ_select_live_rules_and_sync() {
        let mut live = ChampSelectLive {
            local_cell_id: 0,
            my_team: vec![
                ChampSelectSlot { cell_id: 0, summoner_id: 1, puuid: "me".into(), champion_id: 147, selected_skin_id: 147001, position: "中单".into(), is_self: true },
                ChampSelectSlot { cell_id: 1, summoner_id: 2, puuid: String::new(), champion_id: 103, selected_skin_id: 0, position: "上单".into(), is_self: false },
            ],
            current_champion_id: 147,
            current_champion_name: "星籁歌姬".into(),
            bench: vec![BenchChampion { champion_id: 145, is_priority: false }],
            bench_enabled: true,
            allow_subset_champion_picks: true,
            allow_rerolling: true,
            rerolls_remaining: 2,
            timer_phase: "FINALIZATION".into(),
            pickable_champion_ids: vec![145],
            ..ChampSelectLive::default()
        };
        assert!(live.can_use_bench());
        assert!(live.can_swap(145));
        assert!(!live.can_swap(236)); // not pickable in this session
        assert!(!live.can_swap(147)); // already mine
        assert!(live.show_reroll());
        assert!(live.can_reroll());
        assert_eq!(live.phase_label(), "最终确认");

        // BAN_PICK is only usable with subset picks, PLANNING never is.
        live.timer_phase = "BAN_PICK".into();
        assert!(live.can_use_bench());
        live.allow_subset_champion_picks = false;
        assert!(!live.can_use_bench());
        assert!(!live.can_swap(145));
        live.timer_phase = "PLANNING".into();
        assert!(!live.can_use_bench());

        // Reroll button hidden once no rerolls remain and no legacy finalization.
        live.rerolls_remaining = 0;
        assert!(!live.show_reroll());
        assert!(!live.can_reroll());
        live.timer_phase = "FINALIZATION".into();
        live.allow_rerolling = true;
        assert!(live.show_reroll());

        // Teammates keep their cached history but follow the newest picks.
        let mut info = ChampSelectInfo {
            teammates: vec![
                Teammate { cell_id: 1, puuid: "ally".into(), name: "队友 #A".into(), is_self: false, position: "上单".into(), champion_id: 0, matches: vec![] },
                Teammate { cell_id: 0, puuid: "me".into(), name: "我 #B".into(), is_self: true, position: "中单".into(), champion_id: 0, matches: vec![] },
            ],
        };
        live.my_team[0].champion_id = 145;
        live.my_team[1].champion_id = 236;
        info.sync_from_live(&live);
        assert!(info.teammates[0].is_self);
        assert_eq!(info.teammates[0].champion_id, 145);
        assert_eq!(info.teammates[1].champion_id, 236);
        assert_eq!(info.teammates[1].name, "队友 #A");
    }

    #[test]
    fn subset_pick_rules() {
        let mut live = ChampSelectLive {
            timer_phase: "BAN_PICK".into(),
            pick_action_id: 7,
            subset_champions: vec![
                ChampionChoice { champion_id: 122, name: "诺克萨斯之手".into() },
                ChampionChoice { champion_id: 127, name: "冰霜女巫".into() },
            ],
            pickable_champion_ids: vec![122, 127],
            ..ChampSelectLive::default()
        };
        assert!(live.picking_subset());
        assert!(live.can_pick(122));
        assert!(live.can_pick(127));
        assert!(!live.can_pick(0));
        assert!(!live.can_pick(103));

        // Once a champion exists, or without a pending action / offered list, no pick screen.
        live.current_champion_id = 122;
        assert!(!live.picking_subset());
        assert!(!live.can_pick(127));
        live.current_champion_id = 0;
        live.pick_action_id = 0;
        assert!(!live.picking_subset());
        live.pick_action_id = 7;
        live.timer_phase = "FINALIZATION".into();
        assert!(!live.picking_subset());
        live.timer_phase = "BAN_PICK".into();
        live.subset_champions.clear();
        assert!(!live.picking_subset());
    }

    #[test]
    fn parses_kiwi_augments_from_participant_stats() {
        let body = r#"{
            "gameId": 1, "gameCreation": 0, "gameDuration": 900,
            "gameMode": "KIWI", "queueId": 2400,
            "participants": [{
                "participantId": 1, "teamId": 100, "championId": 103, "championName": "Ahri",
                "stats": {"win": true, "kills": 5, "deaths": 2, "assists": 9,
                    "playerAugment1": 1048, "playerAugment2": 1053, "playerAugment3": 1344, "playerAugment4": 2132,
                    "playerAugment5": 0, "playerAugment6": 0}
            }],
            "participantIdentities": [{"participantId": 1, "player": {"puuid": "me", "gameName": "A", "tagLine": "1"}}]
        }"#;
        let detail = parse_match_detail(body, "me").unwrap();
        assert_eq!(detail.queue, "海克斯大乱斗");
        assert_eq!(detail.players.len(), 1);
        assert_eq!(detail.players[0].augments, vec![1048, 1053, 1344, 2132]);
        assert!(detail.augment_catalog.is_empty());
        // Classic games without augment stats simply carry an empty list.
        let classic = r#"{"gameId":2,"gameCreation":0,"gameDuration":1800,"gameMode":"CLASSIC","queueId":420,"participants":[{"participantId":1,"teamId":100,"championId":103,"championName":"Ahri","stats":{"win":true}}],"participantIdentities":[]}"#;
        assert!(parse_match_detail(classic, "me").unwrap().players[0].augments.is_empty());
    }

    #[test]
    fn live_player_top_champions_and_replay_states() {
        let mk = |champion_id: u32, champion: &str| MatchSummary {
            game_id: 1,
            champion_id,
            champion: champion.to_owned(),
            win: true,
            kills: 0,
            deaths: 0,
            assists: 0,
            cs: 0,
            duration_secs: 0,
            queue: String::new(),
            created_ms: 0,
            ..Default::default()
        };
        let player = LivePlayer {
            matches: vec![
                mk(103, "阿狸"),
                mk(145, "卡莎"),
                mk(103, "阿狸"),
                mk(99, "拉克丝"),
                mk(103, "阿狸"),
                mk(145, "卡莎"),
            ],
            ..Default::default()
        };
        assert_eq!(
            player.top_champions(3),
            vec![
                (103, "阿狸".to_owned(), 3),
                (145, "卡莎".to_owned(), 2),
                (99, "拉克丝".to_owned(), 1),
            ]
        );
        assert_eq!(player.top_champions(2).len(), 2);
        assert!(LivePlayer::default().top_champions(3).is_empty());

        let downloaded = ReplayMetadata { state: "watch".into(), ..Default::default() };
        assert!(downloaded.is_downloaded());
        assert!(!downloaded.is_incompatible());
        assert!(ReplayMetadata { state: "download".into(), ..Default::default() }.can_start_download());
        assert!(ReplayMetadata { state: "downloading".into(), ..Default::default() }.is_downloading());
        assert!(ReplayMetadata { state: "incompatible".into(), ..Default::default() }.is_incompatible());
    }

    #[test]
    fn labels_phases() {
        assert_eq!(phase_label("ChampSelect"), "英雄选择");
        assert_eq!(phase_label("None"), "空闲");
        assert_eq!(phase_label("Lobby"), "房间");
        assert_eq!(phase_label("???"), "未知阶段");
    }
}
