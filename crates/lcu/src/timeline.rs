//! Match timeline parsing and compact post-game summaries.
//!
//! The client exposes one frame per minute under
//! `GET /lol-match-history/v1/game-timelines/{gameId}`: each frame carries every
//! participant's position, gold / XP / level, minion and jungle-camp counts, plus
//! the minute's events (kills, elite monsters, buildings…). From that we build:
//! * a chronological key-event list (kills, objectives, towers / inhibitors), and
//! * a heuristic jungler profile (10-minute camp count, kill participation and
//!   zone distribution over the first ten minutes) when a real Summoner's Rift
//!   jungle path exists.
//!
//! Jungle zones are derived from the game's own map coordinates (0–14870 ×
//! 0–14980) and are labelled as derived estimates, not client-provided roles.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::models::{MatchDetail, MatchPlayer};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MatchTimeline {
    #[serde(default)]
    pub frames: Vec<TimelineFrame>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TimelineFrame {
    #[serde(default)]
    pub timestamp: u64,
    #[serde(default)]
    pub events: Vec<TimelineEvent>,
    #[serde(default)]
    pub participant_frames: HashMap<String, ParticipantFrame>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ParticipantFrame {
    #[serde(default)]
    pub participant_id: u32,
    #[serde(default)]
    pub level: u32,
    #[serde(default)]
    pub current_gold: u32,
    #[serde(default)]
    pub total_gold: u32,
    #[serde(default)]
    pub xp: u32,
    #[serde(default)]
    pub minions_killed: u32,
    #[serde(default)]
    pub jungle_minions_killed: u32,
    #[serde(default)]
    pub position: Option<TimelinePosition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TimelinePosition {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEvent {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub timestamp: u64,
    #[serde(default)]
    pub participant_id: u32,
    #[serde(default)]
    pub killer_id: i64,
    #[serde(default)]
    pub victim_id: i64,
    #[serde(default)]
    pub assisting_participant_ids: Vec<i64>,
    #[serde(default)]
    pub team_id: u32,
    #[serde(default)]
    pub monster_type: String,
    #[serde(default)]
    pub monster_sub_type: String,
    #[serde(default)]
    pub building_type: String,
    #[serde(default)]
    pub lane_type: String,
    #[serde(default)]
    pub tower_type: String,
    #[serde(default)]
    pub position: Option<TimelinePosition>,
}

/// One compact, human-readable line on the match timeline.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TimelineEntry {
    pub timestamp_ms: u64,
    /// mm:ss
    pub time_text: String,
    /// "kill" | "objective" | "building"
    pub kind: String,
    /// 100 / 200 for the side credited with the event, if known.
    pub team_id: Option<u32>,
    pub title: String,
    pub detail: String,
}

/// First-ten-minute jungler profile derived from timeline frames.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JungleProfile {
    pub participant_id: u32,
    pub name: String,
    pub champion: String,
    pub champion_id: u32,
    pub team_id: u32,
    pub jungle_at_10: u32,
    pub jungle_final: u32,
    pub own_jungle_pct: u8,
    pub enemy_jungle_pct: u8,
    pub river_pct: u8,
    pub lane_pct: u8,
    pub base_pct: u8,
    pub kill_participation_pct: u8,
    /// Minute 1–10 zone codes: (minute, "野" / "反" / "河" / "线" / "基").
    pub zone_strip: Vec<(u32, String)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TimelineSummary {
    pub entries: Vec<TimelineEntry>,
    pub kills: usize,
    pub objectives: usize,
    pub buildings: usize,
    pub junglers: Vec<JungleProfile>,
    /// Per-minute gold advantage of blue team (100) minus red team (200): (minute, diff).
    pub gold_diff: Vec<(u32, i32)>,
}

/// Parse `GET /lol-match-history/v1/game-timelines/{gameId}`.
pub fn parse_timeline(body: &str) -> Result<MatchTimeline, serde_json::Error> {
    serde_json::from_str(body)
}

pub fn format_game_time(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

fn player_by_id<'a>(players: &'a HashMap<u32, &'a MatchPlayer>, id: i64) -> Option<&'a MatchPlayer> {
    let id = u32::try_from(id).ok()?;
    players.get(&id).copied()
}

fn player_label(players: &HashMap<u32, &MatchPlayer>, id: i64) -> Option<String> {
    let player = player_by_id(players, id)?;
    let champion = player.champion.trim();
    if !champion.is_empty() {
        Some(champion.to_owned())
    } else if !player.name.trim().is_empty() {
        Some(player.name.clone())
    } else {
        Some(format!("玩家 {}", player.participant_id))
    }
}

fn team_label(team_id: Option<u32>) -> &'static str {
    match team_id {
        Some(100) => "蓝方",
        Some(200) => "红方",
        _ => "",
    }
}

fn event_team(event: &TimelineEvent, players: &HashMap<u32, &MatchPlayer>, building: bool) -> Option<u32> {
    if let Some(player) = player_by_id(players, event.killer_id) {
        if matches!(player.team_id, 100 | 200) {
            return Some(player.team_id);
        }
    }
    if let Some(&assist) = event.assisting_participant_ids.first() {
        if let Some(player) = player_by_id(players, assist) {
            if matches!(player.team_id, 100 | 200) {
                return Some(player.team_id);
            }
        }
    }
    if building && matches!(event.team_id, 100 | 200) {
        // BUILDING_KILL.teamId is the owner of the destroyed building.
        return Some(300 - event.team_id);
    }
    matches!(event.team_id, 100 | 200).then_some(event.team_id)
}

fn dragon_label(sub_type: &str) -> String {
    match sub_type.to_ascii_uppercase().as_str() {
        "FIRE_DRAGON" => "火龙".to_owned(),
        "WATER_DRAGON" => "水龙".to_owned(),
        "EARTH_DRAGON" => "土龙".to_owned(),
        "AIR_DRAGON" => "风龙".to_owned(),
        "HEXTECH_DRAGON" => "海克斯龙".to_owned(),
        "CHEMTECH_DRAGON" => "炼金龙".to_owned(),
        "ELDER_DRAGON" => "远古巨龙".to_owned(),
        _ => sub_type.replace('_', " ").trim().to_owned(),
    }
}

fn monster_label(event: &TimelineEvent) -> String {
    match event.monster_type.to_ascii_uppercase().as_str() {
        "DRAGON" => {
            let sub = dragon_label(&event.monster_sub_type);
            if sub.is_empty() { "巨龙".to_owned() } else { format!("巨龙（{sub}）") }
        }
        "BARON_NASHOR" => "纳什男爵".to_owned(),
        "RIFT_HERALD" => "峡谷先锋".to_owned(),
        "HORDE" => "虚空巢虫".to_owned(),
        "ATAKHAN" => "阿塔坎".to_owned(),
        other if !other.is_empty() => other.replace('_', " "),
        _ => "野区资源".to_owned(),
    }
}

fn lane_label(lane_type: &str) -> &'static str {
    match lane_type.to_ascii_uppercase().as_str() {
        "TOP_LANE" => "上路",
        "MID_LANE" => "中路",
        "BOT_LANE" => "下路",
        _ => "",
    }
}

fn building_label(event: &TimelineEvent) -> String {
    let lane = lane_label(&event.lane_type);
    match event.building_type.to_ascii_uppercase().as_str() {
        "TOWER_BUILDING" => {
            let tower = match event.tower_type.to_ascii_uppercase().as_str() {
                "OUTER_TURRET" => "外塔",
                "INNER_TURRET" => "内塔",
                "BASE_TURRET" => "高地塔",
                "NEXUS_TURRET" => "门牙塔",
                _ => "防御塔",
            };
            if lane.is_empty() { tower.to_owned() } else { format!("{lane}{tower}") }
        }
        "INHIBITOR_BUILDING" => {
            if lane.is_empty() { "召唤水晶".to_owned() } else { format!("{lane}召唤水晶") }
        }
        "NEXUS" | "NEXUS_BUILDING" => "水晶枢纽".to_owned(),
        other if !other.is_empty() => other.replace('_', " "),
        _ => "建筑".to_owned(),
    }
}

/// Absolute Summoner's Rift region for a map coordinate.
fn absolute_region(x: f64, y: f64) -> &'static str {
    const CENTER: f64 = 14925.0;
    if x * x + y * y < 5000.0 * 5000.0 {
        "base100"
    } else if (14870.0 - x).powi(2) + (14980.0 - y).powi(2) < 5000.0 * 5000.0 {
        "base200"
    } else if x < 2300.0 || y > 12680.0 || y - x > 9000.0 {
        "top"
    } else if y < 2300.0 || x > 12570.0 || x - y > 9000.0 {
        "bot"
    } else if (y - x).abs() <= 1200.0 {
        "mid"
    } else if (x + y - CENTER).abs() <= 1400.0 {
        "river"
    } else if x + y < CENTER {
        "jungle100"
    } else {
        "jungle200"
    }
}

/// Relative zone: "own_jungle" | "enemy_jungle" | "river" | "lane" | "base".
pub fn zone_for_position(x: f64, y: f64, team_id: u32) -> &'static str {
    match absolute_region(x, y) {
        "base100" | "base200" => "base",
        "top" | "mid" | "bot" => "lane",
        "river" => "river",
        "jungle100" => if team_id == 100 { "own_jungle" } else { "enemy_jungle" },
        "jungle200" => if team_id == 200 { "own_jungle" } else { "enemy_jungle" },
        _ => "lane",
    }
}

pub fn zone_code(zone: &str) -> &'static str {
    match zone {
        "own_jungle" => "野",
        "enemy_jungle" => "反",
        "river" => "河",
        "base" => "基",
        _ => "线",
    }
}

fn participant_frame<'a>(frame: &'a TimelineFrame, participant_id: u32) -> Option<&'a ParticipantFrame> {
    if let Some(frame) = frame.participant_frames.get(&participant_id.to_string()) {
        return Some(frame);
    }
    frame.participant_frames.values().find(|entry| entry.participant_id == participant_id)
}

fn build_entries(detail: &MatchDetail, timeline: &MatchTimeline) -> TimelineSummary {
    let players: HashMap<u32, &MatchPlayer> = detail.players.iter().map(|p| (p.participant_id, p)).collect();
    let mut entries: Vec<TimelineEntry> = Vec::new();
    let mut kills = 0usize;
    let mut objectives = 0usize;
    let mut buildings = 0usize;

    for frame in &timeline.frames {
        for event in &frame.events {
            let timestamp_ms = event.timestamp;
            match event.kind.as_str() {
                "CHAMPION_KILL" => {
                    let victim = player_label(&players, event.victim_id).unwrap_or_else(|| "未知玩家".to_owned());
                    let killer = player_label(&players, event.killer_id);
                    let assists: Vec<String> = event
                        .assisting_participant_ids
                        .iter()
                        .filter_map(|id| player_label(&players, *id))
                        .collect();
                    let title = match killer {
                        Some(killer) => format!("{killer} 击杀 {victim}"),
                        None => format!("{victim} 被击杀"),
                    };
                    let detail = if assists.is_empty() {
                        String::new()
                    } else {
                        format!("助攻：{}", assists.join("、"))
                    };
                    let team = player_by_id(&players, event.killer_id).map(|p| p.team_id).filter(|id| matches!(id, 100 | 200));
                    entries.push(TimelineEntry {
                        timestamp_ms,
                        time_text: format_game_time(timestamp_ms),
                        kind: "kill".to_owned(),
                        team_id: team,
                        title,
                        detail,
                    });
                    kills += 1;
                }
                "ELITE_MONSTER_KILL" => {
                    let team = event_team(event, &players, false);
                    let monster = monster_label(event);
                    let prefix = team_label(team);
                    let title = if prefix.is_empty() { format!("击杀 {monster}") } else { format!("{prefix} 击杀 {monster}") };
                    let killer = player_label(&players, event.killer_id)
                        .map(|label| format!("击杀者：{label}"))
                        .unwrap_or_default();
                    entries.push(TimelineEntry {
                        timestamp_ms,
                        time_text: format_game_time(timestamp_ms),
                        kind: "objective".to_owned(),
                        team_id: team,
                        title,
                        detail: killer,
                    });
                    objectives += 1;
                }
                "DRAGON_SOUL_GIVEN" => {
                    let team = event_team(event, &players, false);
                    let prefix = team_label(team);
                    let title = if prefix.is_empty() { "获得 巨龙之魂".to_owned() } else { format!("{prefix} 获得 巨龙之魂") };
                    entries.push(TimelineEntry {
                        timestamp_ms,
                        time_text: format_game_time(timestamp_ms),
                        kind: "objective".to_owned(),
                        team_id: team,
                        title,
                        detail: String::new(),
                    });
                    objectives += 1;
                }
                "BUILDING_KILL" => {
                    let team = event_team(event, &players, true);
                    let building = building_label(event);
                    let prefix = team_label(team);
                    let title = if prefix.is_empty() { format!("摧毁 {building}") } else { format!("{prefix} 摧毁 {building}") };
                    entries.push(TimelineEntry {
                        timestamp_ms,
                        time_text: format_game_time(timestamp_ms),
                        kind: "building".to_owned(),
                        team_id: team,
                        title,
                        detail: String::new(),
                    });
                    buildings += 1;
                }
                _ => {}
            }
        }
    }
    entries.sort_by_key(|entry| entry.timestamp_ms);
    TimelineSummary { entries, kills, objectives, buildings, junglers: Vec::new(), gold_diff: Vec::new() }
}

fn build_gold_diff(detail: &MatchDetail, timeline: &MatchTimeline) -> Vec<(u32, i32)> {
    let team_by_pid: HashMap<u32, u32> = detail.players.iter().map(|p| (p.participant_id, p.team_id)).collect();
    if team_by_pid.is_empty() {
        return Vec::new();
    }
    let mut points: Vec<(u32, i32)> = Vec::new();
    for frame in &timeline.frames {
        if frame.participant_frames.is_empty() {
            continue;
        }
        let mut blue: i64 = 0;
        let mut red: i64 = 0;
        let mut seen_any = false;
        for (key, pf) in &frame.participant_frames {
            let pid = if pf.participant_id > 0 {
                pf.participant_id
            } else {
                key.parse::<u32>().unwrap_or(0)
            };
            match team_by_pid.get(&pid).copied() {
                Some(100) => {
                    blue += i64::from(pf.total_gold);
                    seen_any = true;
                }
                Some(200) => {
                    red += i64::from(pf.total_gold);
                    seen_any = true;
                }
                _ => {}
            }
        }
        if !seen_any || (blue == 0 && red == 0) {
            continue;
        }
        let minute = ((frame.timestamp as f64) / 60_000.0).round() as u32;
        let diff = (blue - red).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        if let Some(last) = points.last_mut() {
            if last.0 == minute {
                last.1 = diff;
                continue;
            }
        }
        points.push((minute, diff));
    }
    points.sort_by_key(|(minute, _)| *minute);
    points
}

fn build_junglers(detail: &MatchDetail, timeline: &MatchTimeline) -> Vec<JungleProfile> {
    let players: HashMap<u32, &MatchPlayer> = detail.players.iter().map(|p| (p.participant_id, p)).collect();
    let Some(final_frame) = timeline.frames.iter().max_by_key(|frame| frame.timestamp) else {
        return Vec::new();
    };
    let reference_frame = timeline
        .frames
        .iter()
        .min_by_key(|frame| (frame.timestamp as i64 - 600_000).abs())
        .unwrap_or(final_frame);
    let mut profiles = Vec::new();

    for team_id in [100u32, 200u32] {
        let mut team_players: Vec<&MatchPlayer> = detail.players.iter().filter(|p| p.team_id == team_id).collect();
        team_players.sort_by_key(|p| p.participant_id);
        let mut best: Option<(u32, u32)> = None;
        for player in &team_players {
            let Some(frame) = participant_frame(reference_frame, player.participant_id) else {
                continue;
            };
            let better = best.is_none_or(|(best_id, best_jungle)| {
                frame.jungle_minions_killed > best_jungle
                    || (frame.jungle_minions_killed == best_jungle && player.participant_id < best_id)
            });
            if better {
                best = Some((player.participant_id, frame.jungle_minions_killed));
            }
        }
        let Some((jungle_pid, jungle_at_10)) = best.filter(|(_, count)| *count >= 10) else {
            continue;
        };
        let Some(player) = players.get(&jungle_pid).copied() else {
            continue;
        };
        let jungle_final = participant_frame(final_frame, jungle_pid)
            .map(|frame| frame.jungle_minions_killed)
            .unwrap_or(jungle_at_10);

        let mut own = 0u32;
        let mut enemy = 0u32;
        let mut river = 0u32;
        let mut lane = 0u32;
        let mut base = 0u32;
        let mut strip: Vec<(u32, String)> = Vec::new();
        for frame in timeline.frames.iter().filter(|frame| frame.timestamp >= 30_000 && frame.timestamp <= 630_000) {
            let Some(participant) = participant_frame(frame, jungle_pid) else {
                continue;
            };
            let Some(position) = participant.position.as_ref() else {
                continue;
            };
            let zone = zone_for_position(position.x, position.y, team_id);
            match zone {
                "own_jungle" => own += 1,
                "enemy_jungle" => enemy += 1,
                "river" => river += 1,
                "base" => base += 1,
                _ => lane += 1,
            }
            let minute = ((frame.timestamp as f64) / 60_000.0).round() as u32;
            if (1..=10).contains(&minute) && !strip.iter().any(|(exists, _)| *exists == minute) {
                strip.push((minute, zone_code(zone).to_owned()));
            }
        }
        strip.sort_by_key(|(minute, _)| *minute);
        let total = own + enemy + river + lane + base;
        let pct = |count: u32| -> u8 {
            if total == 0 { 0 } else { ((count as f32 * 100.0 / total as f32).round() as u8).min(100) }
        };

        let mut team_kills = 0usize;
        let mut participated = 0usize;
        for frame in &timeline.frames {
            for event in &frame.events {
                if event.kind != "CHAMPION_KILL" {
                    continue;
                }
                let Some(killer) = player_by_id(&players, event.killer_id) else {
                    continue;
                };
                if killer.team_id != team_id {
                    continue;
                }
                team_kills += 1;
                if event.killer_id == i64::from(jungle_pid)
                    || event.assisting_participant_ids.iter().any(|id| *id == i64::from(jungle_pid))
                {
                    participated += 1;
                }
            }
        }
        let kill_participation_pct = if team_kills == 0 {
            0
        } else {
            ((participated as f32 * 100.0 / team_kills as f32).round() as u8).min(100)
        };

        profiles.push(JungleProfile {
            participant_id: jungle_pid,
            name: player.name.clone(),
            champion: if player.champion.trim().is_empty() { format!("英雄 {}", player.champion_id) } else { player.champion.clone() },
            champion_id: player.champion_id,
            team_id,
            jungle_at_10,
            jungle_final,
            own_jungle_pct: pct(own),
            enemy_jungle_pct: pct(enemy),
            river_pct: pct(river),
            lane_pct: pct(lane),
            base_pct: pct(base),
            kill_participation_pct,
            zone_strip: strip,
        });
    }
    profiles.sort_by_key(|profile| (profile.team_id, profile.participant_id));
    profiles
}

/// Build the timeline list, gold diff series and heuristic jungler profiles for one match detail.
pub fn summarize(detail: &MatchDetail, timeline: &MatchTimeline) -> TimelineSummary {
    let mut summary = build_entries(detail, timeline);
    summary.junglers = build_junglers(detail, timeline);
    summary.gold_diff = build_gold_diff(detail, timeline);
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_parses_frames_events_and_participant_positions() {
        let body = r#"{"frames":[{"timestamp":0,"events":[],"participantFrames":{"1":{"participantId":1,"position":{"x":3000,"y":7000},"jungleMinionsKilled":0,"minionsKilled":0,"level":1}}},{"timestamp":60000,"events":[{"type":"CHAMPION_KILL","timestamp":39584,"killerId":1,"victimId":6,"assistingParticipantIds":[]},{"type":"ELITE_MONSTER_KILL","timestamp":61000,"killerId":1,"monsterType":"DRAGON","monsterSubType":"FIRE_DRAGON"}],"participantFrames":{"1":{"participantId":1,"position":{"x":3000,"y":7000},"jungleMinionsKilled":4,"minionsKilled":0,"level":2}}}]}"#;
        let timeline = parse_timeline(body).unwrap();
        assert_eq!(timeline.frames.len(), 2);
        assert_eq!(timeline.frames[1].events[0].kind, "CHAMPION_KILL");
        let frame = participant_frame(&timeline.frames[0], 1).unwrap();
        assert_eq!(frame.position.as_ref().unwrap().x, 3000.0);
        assert_eq!(format_game_time(39_584), "00:39");
    }

    #[test]
    fn event_entries_label_kills_objectives_and_buildings() {
        let detail = MatchDetail { game_id: 1, queue: "单双排位".into(), mode: "CLASSIC".into(), duration_secs: 1800, created_ms: 0, players: vec![
            MatchPlayer { participant_id: 1, team_id: 100, champion_id: 147, champion: "萨勒芬妮".into(), ..Default::default() },
            MatchPlayer { participant_id: 6, team_id: 200, champion_id: 222, champion: "金克丝".into(), ..Default::default() },
        ], teams: vec![], augment_catalog: HashMap::new(), item_catalog: HashMap::new(), spell_catalog: HashMap::new(), timeline: None };
        let timeline = MatchTimeline { frames: vec![TimelineFrame { timestamp: 0, events: vec![
            TimelineEvent { kind: "CHAMPION_KILL".into(), timestamp: 60_000, killer_id: 1, victim_id: 6, assisting_participant_ids: vec![], ..Default::default() },
            TimelineEvent { kind: "ELITE_MONSTER_KILL".into(), timestamp: 300_000, killer_id: 1, monster_type: "DRAGON".into(), monster_sub_type: "FIRE_DRAGON".into(), ..Default::default() },
            TimelineEvent { kind: "BUILDING_KILL".into(), timestamp: 420_000, killer_id: 1, team_id: 200, building_type: "TOWER_BUILDING".into(), lane_type: "TOP_LANE".into(), tower_type: "OUTER_TURRET".into(), ..Default::default() },
            TimelineEvent { kind: "BUILDING_KILL".into(), timestamp: 480_000, killer_id: 1, team_id: 200, building_type: "INHIBITOR_BUILDING".into(), lane_type: "MID_LANE".into(), ..Default::default() },
            TimelineEvent { kind: "DRAGON_SOUL_GIVEN".into(), timestamp: 900_000, team_id: 100, ..Default::default() },
        ], participant_frames: HashMap::new() }] };
        let summary = summarize(&detail, &timeline);
        assert_eq!(summary.kills, 1);
        assert_eq!(summary.objectives, 2);
        assert_eq!(summary.buildings, 2);
        let titles: Vec<&str> = summary.entries.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles[0], "萨勒芬妮 击杀 金克丝");
        assert_eq!(titles[1], "蓝方 击杀 巨龙（火龙）");
        assert_eq!(titles[2], "蓝方 摧毁 上路外塔");
        assert_eq!(titles[3], "蓝方 摧毁 中路召唤水晶");
        assert_eq!(titles[4], "蓝方 获得 巨龙之魂");
        assert_eq!(summary.entries[1].team_id, Some(100));
        assert_eq!(summary.entries[2].team_id, Some(100));
    }

    #[test]
    fn zone_classifier_separates_own_enemy_river_lane_and_base() {
        assert_eq!(zone_for_position(3000.0, 7000.0, 100), "own_jungle");
        assert_eq!(zone_for_position(3000.0, 7000.0, 200), "enemy_jungle");
        assert_eq!(zone_for_position(11000.0, 8000.0, 200), "own_jungle");
        assert_eq!(zone_for_position(4000.0, 10925.0, 100), "river");
        assert_eq!(zone_for_position(1500.0, 10500.0, 100), "lane");
        assert_eq!(zone_for_position(700.0, 700.0, 100), "base");
        assert_eq!(zone_code("own_jungle"), "野");
        assert_eq!(zone_code("enemy_jungle"), "反");
    }

    #[test]
    fn jungler_profile_reads_camps_zone_share_and_kill_participation() {
        let mut frames = Vec::new();
        for minute in 0..=10u64 {
            let mut participant_frames = HashMap::new();
            participant_frames.insert("2".to_owned(), ParticipantFrame {
                participant_id: 2,
                jungle_minions_killed: if minute == 0 { 0 } else { (minute as u32) * 4 },
                position: Some(if minute % 3 == 0 { TimelinePosition { x: 4000.0, y: 10925.0 } } else { TimelinePosition { x: 3000.0, y: 7000.0 } }),
                ..Default::default()
            });
            participant_frames.insert("1".to_owned(), ParticipantFrame { participant_id: 1, ..Default::default() });
            frames.push(TimelineFrame { timestamp: minute * 60_000, events: vec![], participant_frames });
        }
        frames[3].events.push(TimelineEvent { kind: "CHAMPION_KILL".into(), timestamp: 180_000, killer_id: 1, victim_id: 6, ..Default::default() });
        frames[4].events.push(TimelineEvent { kind: "CHAMPION_KILL".into(), timestamp: 240_000, killer_id: 2, victim_id: 6, ..Default::default() });
        let timeline = MatchTimeline { frames };
        let detail = MatchDetail { game_id: 1, queue: "单双排位".into(), mode: "CLASSIC".into(), duration_secs: 600, created_ms: 0, players: vec![
            MatchPlayer { participant_id: 1, team_id: 100, champion_id: 147, champion: "萨勒芬妮".into(), ..Default::default() },
            MatchPlayer { participant_id: 2, team_id: 100, champion_id: 64, champion: "盲僧".into(), ..Default::default() },
            MatchPlayer { participant_id: 6, team_id: 200, champion_id: 222, champion: "金克丝".into(), ..Default::default() },
        ], teams: vec![], augment_catalog: HashMap::new(), item_catalog: HashMap::new(), spell_catalog: HashMap::new(), timeline: None };
        let summary = summarize(&detail, &timeline);
        assert_eq!(summary.junglers.len(), 1);
        let jungle = &summary.junglers[0];
        assert_eq!(jungle.participant_id, 2);
        assert_eq!(jungle.jungle_at_10, 40);
        assert_eq!(jungle.kill_participation_pct, 50);
        assert!(jungle.own_jungle_pct > jungle.river_pct);
        assert!(!jungle.zone_strip.is_empty());
        assert_eq!(zone_code("river"), "河");
    }

    #[test]
    fn gold_diff_tracks_blue_minus_red_per_minute() {
        let detail = MatchDetail {
            game_id: 2,
            queue: "单双排位".into(),
            mode: "CLASSIC".into(),
            duration_secs: 120,
            created_ms: 0,
            players: vec![
                MatchPlayer { participant_id: 1, team_id: 100, ..Default::default() },
                MatchPlayer { participant_id: 6, team_id: 200, ..Default::default() },
            ],
            teams: vec![],
            augment_catalog: HashMap::new(),
            item_catalog: HashMap::new(),
            spell_catalog: HashMap::new(),
            timeline: None,
        };
        let mk_frame = |min: u64, blue: u32, red: u32| {
            let mut participant_frames = HashMap::new();
            participant_frames.insert("1".into(), ParticipantFrame { participant_id: 1, total_gold: blue, ..Default::default() });
            participant_frames.insert("6".into(), ParticipantFrame { participant_id: 6, total_gold: red, ..Default::default() });
            TimelineFrame { timestamp: min * 60_000, events: vec![], participant_frames }
        };
        let timeline = MatchTimeline { frames: vec![mk_frame(0, 500, 500), mk_frame(1, 1400, 1100), mk_frame(2, 2000, 2600)] };
        let summary = summarize(&detail, &timeline);
        assert_eq!(summary.gold_diff, vec![(0, 0), (1, 300), (2, -600)]);
    }
}
