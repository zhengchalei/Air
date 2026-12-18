//! Demo data shown while no League Client is reachable.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::{MatchDetail, MatchPlayer, MatchSummary, RankedEntry, Summoner};
use crate::timeline::{MatchTimeline, ParticipantFrame, TimelineEvent, TimelineFrame, TimelinePosition};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

pub fn demo_summoner() -> Summoner {
    Summoner {
        puuid: "demo-puuid".into(),
        game_name: "星籁歌姬".into(),
        tag_line: "AIR".into(),
        display_name: "星籁歌姬".into(),
        summoner_level: 512,
        profile_icon_id: 29,
        server: String::new(),
    }
}

/// Demo matches as (champion id, champion name, win, k/d/a, cs, duration, queue, hours ago).
const DEMO_ROWS: [(u32, &str, bool, u32, u32, u32, u32, u32, &str, i64); 14] = [
    (147, "萨勒芬妮", true, 4, 1, 21, 42, 1980, "单双排位", 2),
    (103, "阿狸", true, 11, 2, 7, 214, 1745, "单双排位", 4),
    (145, "卡莎", false, 6, 5, 4, 248, 2010, "单双排位", 20),
    (222, "金克丝", true, 14, 3, 9, 302, 2280, "灵活排位", 27),
    (99, "拉克丝", true, 3, 0, 18, 35, 1560, "海克斯大乱斗", 44),
    (84, "阿卡丽", false, 8, 7, 2, 231, 1890, "单双排位", 49),
    (893, "永恩", true, 12, 2, 5, 266, 2050, "灵活排位", 72),
    (16, "娑娜", true, 1, 2, 24, 12, 1435, "极地大乱斗", 96),
    (64, "李青", true, 9, 4, 15, 188, 1910, "单双排位", 110),
    (412, "锤石", false, 1, 6, 19, 28, 1720, "单双排位", 134),
    (236, "卢锡安", true, 13, 3, 6, 271, 1840, "海克斯大乱斗", 152),
    (238, "劫", false, 7, 8, 3, 195, 1760, "灵活排位", 176),
    (81, "易", true, 16, 5, 8, 244, 2130, "灵活排位", 203),
    (22, "寒冰射手", true, 5, 6, 11, 210, 1695, "单双排位", 230),
];

/// Demo rank: emerald solo queue and a gold flex queue so both card states are visible.
pub fn demo_ranked() -> Vec<RankedEntry> {
    vec![
        RankedEntry {
            queue_key: "RANKED_SOLO_5x5".into(),
            tier: "EMERALD".into(),
            division: "I".into(),
            league_points: 85,
            wins: 27,
            losses: 20,
            is_provisional: false,
            provisional_remaining: 0,
            highest_tier: "DIAMOND".into(),
            highest_division: "II".into(),
        },
        RankedEntry {
            queue_key: "RANKED_FLEX_SR".into(),
            tier: "GOLD".into(),
            division: "IV".into(),
            league_points: 42,
            wins: 8,
            losses: 6,
            is_provisional: false,
            provisional_remaining: 0,
            highest_tier: "PLATINUM".into(),
            highest_division: "IV".into(),
        },
    ]
}

/// Deterministic gold / damage / damage-taken for one demo slot, shared by the
/// demo match list and detail scoreboard so recent-analysis numbers agree.
fn demo_player_metrics(slot: usize, kills: u32, deaths: u32, assists: u32, cs: u32) -> (u32, u32, u32) {
    let gold = 7_500 + cs * 13 + kills * 320 + assists * 90;
    let damage = 11_000 + kills * 2_400 + assists * 420 + (slot as u32 % 4) * 1_300;
    let damage_taken = 9_000 + deaths * 1_900 + (slot as u32 % 3) * 2_100;
    (gold, damage, damage_taken)
}

pub fn demo_matches() -> Vec<MatchSummary> {
    let now = now_ms();
    let hour = 3_600_000_i64;
    let participant_puuids: Vec<String> = DEMO_ROSTER.iter().map(|(id, ..)| (*id).to_owned()).collect();
    DEMO_ROWS
        .iter()
        .enumerate()
        .map(|(i, &(champion_id, champion, win, kills, deaths, assists, cs, duration_secs, queue, hours_ago))| {
            let (gold, damage, damage_taken) = demo_player_metrics(0, kills, deaths, assists, cs);
            let (mut team_gold, mut team_damage, mut team_damage_taken) = (gold, damage, damage_taken);
            for ally in 0..4_u32 {
                let (g, d, dt) = demo_player_metrics(
                    1 + ally as usize,
                    2 + ally * 2,
                    1 + ally % 3,
                    9 + ally * 3,
                    24 + ally * 48,
                );
                team_gold += g;
                team_damage += d;
                team_damage_taken += dt;
            }
            MatchSummary {
            game_id: 1_000_000 + i as i64,
            champion_id,
            champion: champion.to_owned(),
            win,
            kills,
            deaths,
            assists,
            cs,
            duration_secs,
            queue: queue.to_owned(),
            created_ms: now - hours_ago * hour,
            opponent_puuids: (0..5)
                .map(|k| DEMO_ROSTER[5 + ((i + k) % 5)].0.to_owned())
                .collect(),
            participant_puuids: participant_puuids.clone(),
            // The owner is participant 1 (slot 0) in demo_detail_for.
            items: demo_items(0),
            damage,
            damage_taken,
            gold,
            team_damage,
            team_damage_taken,
            team_gold,
            spell1: 4,
            spell2: if i % 2 == 0 { 14 } else { 32 },
            champ_level: 16 + (i as u32 % 3),
            largest_multi_kill: if i == 0 { 3 } else if win && i % 3 == 0 { 2 } else { 1 },
            team_kills: kills + 18,
            }
        })
        .collect()
}

/// Deterministic solo-queue rank for a demo account, used by match cards and
/// the scoreboard rank badges / match averages.
pub fn demo_player_rank(puuid: &str) -> crate::models::PlayerRank {
    if puuid == "demo-puuid" || puuid.is_empty() {
        return crate::models::PlayerRank::from_entries(&demo_ranked());
    }
    let index = DEMO_ROSTER.iter().position(|(id, ..)| *id == puuid).unwrap_or(0);
    const RANKS: [(&str, &str); 9] = [
        ("EMERALD", "II"),
        ("PLATINUM", "I"),
        ("EMERALD", "III"),
        ("GOLD", "I"),
        ("DIAMOND", "IV"),
        ("PLATINUM", "II"),
        ("EMERALD", "IV"),
        ("GOLD", "II"),
        ("DIAMOND", "III"),
    ];
    let (tier, division) = RANKS[index.saturating_sub(1) % RANKS.len()];
    crate::models::PlayerRank {
        tier: tier.to_owned(),
        division: division.to_owned(),
        league_points: 40 + (index as u32 * 7) % 50,
        queue: "RANKED_SOLO_5x5".to_owned(),
    }
}

/// One demo account: (puuid, gameName, tagLine, level, profileIconId).
const DEMO_ROSTER: [(&str, &str, &str, u32, i64); 10] = [
    ("demo-puuid", "星籁歌姬", "AIR", 512, 29),
    ("demo-ally-0", "雾雨", "2871", 287, 782),
    ("demo-ally-1", "晚风", "6688", 156, 541),
    ("demo-ally-2", "星屑", "1204", 88, 69),
    ("demo-ally-3", "青岚", "5521", 401, 23),
    ("demo-enemy-0", "夜行者", "9001", 433, 20),
    ("demo-enemy-1", "剑意", "9002", 210, 588),
    ("demo-enemy-2", "寒霜", "9003", 77, 22),
    ("demo-enemy-3", "晨曦", "9004", 199, 456),
    ("demo-enemy-4", "游星", "9005", 64, 11),
];

/// Demo champion picks for the four allies and five enemies.
const DEMO_ALLIES: [(u32, &str); 4] = [(103, "阿狸"), (412, "锤石"), (236, "卢锡安"), (64, "李青")];
const DEMO_ENEMIES: [(u32, &str); 5] =
    [(238, "劫"), (81, "易"), (22, "艾希"), (89, "蕾欧娜"), (432, "巴德")];

fn demo_summoner_at(index: usize) -> Summoner {
    let (puuid, game_name, tag_line, level, icon) = DEMO_ROSTER[index];
    Summoner {
        puuid: puuid.into(),
        game_name: game_name.into(),
        tag_line: tag_line.into(),
        display_name: game_name.into(),
        summoner_level: level,
        profile_icon_id: icon,
        server: String::new(),
    }
}

/// All demo accounts, used by the offline search box.
pub fn demo_roster() -> Vec<Summoner> {
    (0..DEMO_ROSTER.len()).map(demo_summoner_at).collect()
}

/// Offline stand-in for a player search: matches PUUID, name#tag or a name part.
pub fn demo_search(input: &str) -> Vec<Summoner> {
    let text = input.trim().to_ascii_lowercase();
    if text.is_empty() {
        return Vec::new();
    }
    let compact = text.replace(" #", "#");
    demo_roster()
        .into_iter()
        .filter(|summoner| {
            let name = summoner.game_name.to_ascii_lowercase();
            let display = summoner.display().to_ascii_lowercase();
            let display_compact = display.replace(" #", "#");
            summoner.puuid.eq_ignore_ascii_case(&text)
                || display_compact == compact
                || (text.contains('#') && display_compact.ends_with(&compact))
                || (!text.contains('#') && name.contains(&text))
        })
        .take(8)
        .collect()
}

/// Ranked standing of a demo player: the local account has two queues, every
/// other demo account shares a diamond/platinum profile.
fn demo_ranked_for(puuid: &str) -> Vec<RankedEntry> {
    if puuid == "demo-puuid" || puuid.is_empty() {
        return demo_ranked();
    }
    vec![
        RankedEntry {
            queue_key: "RANKED_SOLO_5x5".into(),
            tier: "DIAMOND".into(),
            division: "IV".into(),
            league_points: 42,
            wins: 31,
            losses: 22,
            is_provisional: false,
            provisional_remaining: 0,
            highest_tier: "DIAMOND".into(),
            highest_division: "II".into(),
        },
        RankedEntry {
            queue_key: "RANKED_FLEX_SR".into(),
            tier: "PLATINUM".into(),
            division: "I".into(),
            league_points: 68,
            wins: 12,
            losses: 9,
            is_provisional: false,
            provisional_remaining: 0,
            highest_tier: "DIAMOND".into(),
            highest_division: "IV".into(),
        },
    ]
}

/// A complete demo profile for the player-query page.
pub struct DemoPlayer {
    pub summoner: Summoner,
    pub ranked: Vec<RankedEntry>,
    pub matches: Vec<MatchSummary>,
}

pub fn demo_player(puuid: &str) -> Option<DemoPlayer> {
    let index = DEMO_ROSTER.iter().position(|(id, ..)| *id == puuid)?;
    let summoner = demo_summoner_at(index);
    Some(DemoPlayer {
        ranked: demo_ranked_for(&summoner.puuid),
        summoner,
        matches: demo_matches(),
    })
}

fn demo_items(slot: usize) -> [u32; 7] {
    const SETS: [[u32; 7]; 4] = [
        [6655, 3020, 3089, 3135, 3157, 3116, 3340],
        [2065, 3117, 3190, 3050, 3107, 0, 3364],
        [3153, 3006, 6672, 3036, 3072, 3033, 3340],
        [6610, 3047, 3742, 3035, 3075, 3065, 3364],
    ];
    SETS[slot % SETS.len()]
}

fn demo_spells(slot: usize) -> (u32, u32) {
    const PAIRS: [(u32, u32); 5] = [(4, 14), (4, 7), (4, 3), (14, 4), (11, 4)];
    PAIRS[slot % PAIRS.len()]
}

/// Demo 海克斯大乱斗 augments (real client ids, Chinese names, rarity and icons).
const DEMO_AUGMENTS: [(u32, &str, &str, &str); 16] = [
    (1048, "珠光护手", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/JeweledGauntlet_small.png"),
    (1053, "科学狂人", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/MadScientist_small.png"),
    (1344, "最终形态", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Kiwi/Augments/Icons/FinalForm_small.png"),
    (2132, "术士果汁盒", "kGold", "/lol-game-data/assets/ASSETS/UX/Kiwi/Augments/Icons/WarlockJuicebox_small.png"),
    (1154, "海牛阿福的勇士", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Kiwi/Augments/Icons/Quest_UrfsChampion_small.png"),
    (1092, "易损", "kGold", "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/Vulnerability_small.png"),
    (1041, "歌利亚巨人", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/Goliath_small.png"),
    (1068, "循环往复", "kGold", "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/Recursion_small.png"),
    (1329, "史上最大雪球", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Kiwi/Augments/Icons/BiggestSnowballEver_small.png"),
    (2104, "灵魄炸弹", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Kiwi/Augments/Icons/SpiritBomb_small.png"),
    (2087, "大法师", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/Eureka_small.png"),
    (1004, "回归基本功", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/BackToBasics_small.png"),
    (1403, "属性叠属性！", "kGold", "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/StatsOnStats_small.png"),
    (1225, "双刀流", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Cherry/Augments/Icons/DualWield_small.png"),
    (3123, "珠光手镯", "kGold", "/lol-game-data/assets/ASSETS/UX/Kiwi/Augments/Icons/GenericAbilityAugmentIcon_Gold.png"),
    (3149, "一起抱抱", "kPrismatic", "/lol-game-data/assets/ASSETS/UX/Kiwi/Augments/Icons/EmpyreamPromise_small.png"),
];

/// Augment catalog bundled with the offline demo data.
pub fn demo_augment_catalog() -> std::collections::HashMap<u32, crate::models::AugmentInfo> {
    DEMO_AUGMENTS
        .iter()
        .map(|(id, name, rarity, icon)| {
            (
                *id,
                crate::models::AugmentInfo {
                    id: *id,
                    name: (*name).to_owned(),
                    rarity: (*rarity).to_owned(),
                    icon_path: (*icon).to_owned(),
                    description: String::new(),
                },
            )
        })
        .collect()
}

/// Build a ten-player scoreboard for a demo match so the detail view also works offline.
pub fn demo_detail_for(game_id: i64, owner_puuid: &str) -> Option<MatchDetail> {
    let summary = demo_matches().into_iter().find(|m| m.game_id == game_id)?;
    // Only 海克斯大乱斗 carries augments; plain 极地大乱斗 has none.
    let is_hex = summary.queue == "海克斯大乱斗";
    let owner = if owner_puuid.trim().is_empty() { "demo-puuid" } else { owner_puuid };
    let mut players: Vec<MatchPlayer> = Vec::with_capacity(10);
    let mut push_player = |participant_id: u32,
                           team_id: u32,
                           roster_index: usize,
                           champion_id: u32,
                           champion: &str,
                           win: bool,
                           kills: u32,
                           deaths: u32,
                           assists: u32,
                           cs: u32| {
        let summoner = demo_summoner_at(roster_index);
        let slot = (participant_id - 1) as usize;
        let team_slot = if team_id == 100 { participant_id.saturating_sub(1) } else { participant_id.saturating_sub(6) } as usize;
        let team_position = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"]
            .get(team_slot % 5)
            .copied()
            .unwrap_or("")
            .to_owned();
        let (spell1, spell2) = demo_spells(slot);
        let gold = 7_500 + cs * 13 + kills * 320 + assists * 90;
        let damage = 11_000 + kills * 2_400 + assists * 420 + (slot as u32 % 4) * 1_300;
        let augments: Vec<u32> = if is_hex {
            (0..4)
                .map(|k| DEMO_AUGMENTS[(slot + k * 3) % DEMO_AUGMENTS.len()].0)
                .collect()
        } else {
            Vec::new()
        };
        let damage_taken = 9_000 + deaths * 1_900 + (slot as u32 % 3) * 2_100;
        let magic = match slot % 3 {
            0 => damage * 78 / 100,
            1 => damage * 16 / 100,
            _ => damage * 42 / 100,
        };
        let physical = match slot % 3 {
            0 => damage * 14 / 100,
            1 => damage * 78 / 100,
            _ => damage * 52 / 100,
        };
        players.push(MatchPlayer {
            participant_id,
            team_id,
            champion_id,
            champion: champion.into(),
            name: summoner.display(),
            puuid: summoner.puuid.clone(),
            is_me: summoner.puuid == owner,
            win,
            kills,
            deaths,
            assists,
            cs,
            level: 11 + ((slot as u32 + game_id as u32) % 8),
            spell1,
            spell2,
            team_position,
            items: demo_items(slot),
            gold,
            damage,
            damage_taken,
            damage_physical: physical,
            damage_magic: magic,
            damage_true: damage.saturating_sub(physical + magic),
            vision_score: 11 + (slot as u32 * 5) % 30,
            largest_multi_kill: if kills >= 12 { 4 } else if kills >= 8 { 3 } else if kills >= 5 { 2 } else { 1 },
            augments,
            rank: Some(demo_player_rank(&summoner.puuid)),
        });
    };

    push_player(
        1,
        100,
        0,
        summary.champion_id,
        &summary.champion,
        summary.win,
        summary.kills,
        summary.deaths,
        summary.assists,
        summary.cs,
    );
    for (i, (champion_id, champion)) in DEMO_ALLIES.iter().enumerate() {
        let index = i as u32;
        push_player(
            2 + index,
            100,
            1 + i,
            *champion_id,
            champion,
            summary.win,
            2 + index * 2,
            1 + index % 3,
            9 + index * 3,
            24 + index * 48,
        );
    }
    for (i, (champion_id, champion)) in DEMO_ENEMIES.iter().enumerate() {
        let index = i as u32;
        push_player(
            6 + index,
            200,
            5 + i,
            *champion_id,
            champion,
            !summary.win,
            1 + index * 2,
            2 + index % 4,
            4 + index * 2,
            18 + index * 40,
        );
    }

    let teams = vec![
        demo_team(100, summary.win, &players),
        demo_team(200, !summary.win, &players),
    ];
    Some(MatchDetail {
        game_id: summary.game_id,
        queue: summary.queue,
        mode: "CLASSIC".into(),
        duration_secs: summary.duration_secs,
        created_ms: summary.created_ms,
        players,
        teams,
        augment_catalog: if is_hex { demo_augment_catalog() } else { std::collections::HashMap::new() },
        item_catalog: std::collections::HashMap::new(),
        spell_catalog: std::collections::HashMap::new(),
        timeline: None,
    })
}

fn demo_team(team_id: u32, win: bool, players: &[MatchPlayer]) -> crate::models::MatchTeam {
    let side: Vec<&MatchPlayer> = players.iter().filter(|p| p.team_id == team_id).collect();
    crate::models::MatchTeam {
        team_id,
        win,
        kills: side.iter().map(|p| p.kills).sum(),
        deaths: side.iter().map(|p| p.deaths).sum(),
        assists: side.iter().map(|p| p.assists).sum(),
        gold: side.iter().map(|p| p.gold).sum(),
        damage: side.iter().map(|p| p.damage).sum(),
        towers: if win { 9 } else { 3 },
        dragons: if win { 3 } else { 1 },
        barons: u32::from(win),
        inhibitors: if win { 2 } else { 0 },
        heralds: if win { 2 } else { 0 },
        first_blood: win,
    }
}

/// Deterministic demo timeline (minute frames + kills / objectives / buildings)
/// so the timeline panel and jungler summary can be inspected offline.
pub fn demo_timeline_for(detail: &MatchDetail) -> MatchTimeline {
    let duration_ms = u64::from(detail.duration_secs.max(60)) * 1000;
    let is_aram = detail.queue.contains("大乱斗");
    let mut timestamps: Vec<u64> = (0..=duration_ms / 60_000)
        .map(|minute| minute * 60_000)
        .filter(|ts| *ts < duration_ms)
        .collect();
    timestamps.push(duration_ms);
    let mut frames: Vec<TimelineFrame> = timestamps
        .iter()
        .map(|timestamp| TimelineFrame { timestamp: *timestamp, events: Vec::new(), participant_frames: HashMap::new() })
        .collect();

    let lane_point = |team_id: u32, role: usize, minute: u64| -> (f64, f64) {
        let wobble = if minute % 2 == 0 { 0.0 } else { 420.0 };
        match (team_id, role) {
            (100, 0) => (1500.0 + wobble, 10_500.0),
            (100, 2) => (6000.0 + wobble, 6000.0),
            (100, _) => (10_500.0 - wobble, 1300.0 + wobble / 2.0),
            (200, 0) => (4500.0 + wobble, 12_800.0),
            (200, 2) => (8500.0 + wobble, 8500.0),
            (200, _) => (12_500.0 - wobble, 2500.0 + wobble / 2.0),
            _ => (7000.0, 7900.0),
        }
    };
    let jungle_point = |team_id: u32, minute: u64| -> (f64, f64) {
        // 0/1 = own jungle camps, 2 = river, 3 = enemy jungle.
        let schedule = [0usize, 0, 0, 1, 0, 2, 0, 3, 1, 0, 2, 0];
        match (team_id, schedule[(minute as usize) % schedule.len()]) {
            (100, 0) => (3000.0, 7000.0),
            (100, 1) => (3500.0, 8500.0),
            (100, 2) => (4000.0, 10_925.0),
            (100, 3) => (11_000.0, 8000.0),
            (200, 0) => (11_000.0, 8000.0),
            (200, 1) => (11_600.0, 7000.0),
            (200, 2) => (10_500.0, 4425.0),
            (200, 3) => (3000.0, 7000.0),
            _ => (7000.0, 7900.0),
        }
    };

    let mut teams_players: HashMap<u32, Vec<&MatchPlayer>> = HashMap::new();
    for team_id in [100u32, 200u32] {
        let mut players: Vec<&MatchPlayer> = detail.players.iter().filter(|p| p.team_id == team_id).collect();
        players.sort_by_key(|p| p.participant_id);
        teams_players.insert(team_id, players);
    }

    for frame in &mut frames {
        let minute = frame.timestamp / 60_000;
        let fraction = if duration_ms == 0 { 0.0 } else { frame.timestamp as f64 / duration_ms as f64 };
        for (team_id, players) in &teams_players {
            for (rank, player) in players.iter().enumerate() {
                let is_jungle = !is_aram && rank == 1;
                let (x, y) = if is_aram {
                    (7000.0 + rank as f64 * 120.0, 7900.0 + rank as f64 * 90.0)
                } else if is_jungle {
                    jungle_point(*team_id, minute)
                } else {
                    let role = match rank {
                        0 => 0,
                        2 => 2,
                        _ => 3,
                    };
                    lane_point(*team_id, role, minute)
                };
                let total_gold = (500.0 + fraction * (9500.0 + rank as f64 * 1800.0)) as u32;
                let level = (1.0 + fraction * 16.0).floor().clamp(1.0, 18.0) as u32;
                let jungle_minions = if is_jungle { (minute as u32 * 4 + (minute as u32 / 2)).min(240) } else { 0 };
                let minions = if is_jungle {
                    minute as u32
                } else if is_aram {
                    (minute as u32 * 4).min(180)
                } else {
                    (minute as u32 * 6 + rank as u32 * 2).min(260)
                };
                frame.participant_frames.insert(
                    player.participant_id.to_string(),
                    ParticipantFrame {
                        participant_id: player.participant_id,
                        level,
                        current_gold: (total_gold / 4).max(200),
                        total_gold,
                        xp: total_gold * 3 / 2,
                        minions_killed: minions,
                        jungle_minions_killed: jungle_minions,
                        position: Some(TimelinePosition { x, y }),
                    },
                );
            }
        }
    }

    let mut events: Vec<TimelineEvent> = Vec::new();
    let mut kill_specs: Vec<(u32, u32)> = Vec::new();
    for team_id in [100u32, 200u32] {
        let Some(players) = teams_players.get(&team_id) else {
            continue;
        };
        let enemies = teams_players.get(&(300 - team_id)).cloned().unwrap_or_default();
        if enemies.is_empty() {
            continue;
        }
        for player in players {
            for index in 0..player.kills {
                let victim = enemies[((index + player.participant_id) as usize) % enemies.len()];
                if victim.participant_id != player.participant_id {
                    kill_specs.push((player.participant_id, victim.participant_id));
                }
            }
        }
    }
    kill_specs.sort_unstable();
    let kill_count = kill_specs.len();
    if kill_count > 0 {
        let start = 60_000u64;
        let end = duration_ms.saturating_sub(45_000).max(start + 1000);
        for (index, (killer_id, victim_id)) in kill_specs.into_iter().enumerate() {
            let timestamp = if kill_count <= 1 {
                (start + end) / 2
            } else {
                start + (end - start) * index as u64 / (kill_count - 1) as u64
            };
            let teammates = teams_players
                .values()
                .find(|players| players.iter().any(|p| p.participant_id == killer_id))
                .cloned()
                .unwrap_or_default();
            let assists: Vec<i64> = teammates
                .iter()
                .filter(|p| p.participant_id != killer_id && p.participant_id != victim_id)
                .take(1 + (index % 2))
                .map(|p| i64::from(p.participant_id))
                .collect();
            events.push(TimelineEvent {
                kind: "CHAMPION_KILL".to_owned(),
                timestamp,
                killer_id: i64::from(killer_id),
                victim_id: i64::from(victim_id),
                assisting_participant_ids: assists,
                ..Default::default()
            });
        }
    }

    if !is_aram {
        let dragon_types = ["FIRE_DRAGON", "WATER_DRAGON", "EARTH_DRAGON", "AIR_DRAGON"];
        for team_id in [100u32, 200u32] {
            let Some(team) = detail.team_by_id(team_id) else {
                continue;
            };
            let Some(players) = teams_players.get(&team_id) else {
                continue;
            };
            let jungler = players.get(1).or_else(|| players.first()).map_or(0, |p| p.participant_id);
            let offset = u64::from(team_id - 100) * 15_000;
            let mut push_monster = |count: u32, first_ms: u64, step_ms: u64, monster_type: &str, sub_type: &str| {
                for index in 0..count {
                    let timestamp = first_ms + offset + u64::from(index) * step_ms;
                    if timestamp + 15_000 >= duration_ms {
                        continue;
                    }
                    events.push(TimelineEvent {
                        kind: "ELITE_MONSTER_KILL".to_owned(),
                        timestamp,
                        killer_id: i64::from(jungler),
                        monster_type: monster_type.to_owned(),
                        monster_sub_type: sub_type.to_owned(),
                        ..Default::default()
                    });
                }
            };
            for index in 0..team.dragons.min(4) {
                push_monster(1, 300_000 + u64::from(index) * 190_000, 0, "DRAGON", dragon_types[index as usize % dragon_types.len()]);
            }
            push_monster(team.heralds.min(2), 480_000 + u64::from(team_id - 100) * 30_000, 200_000, "RIFT_HERALD", "");
            push_monster(team.barons.min(2), 1_200_000 + u64::from(team_id - 100) * 30_000, 260_000, "BARON_NASHOR", "");
        }
    }

    let lane_types = ["TOP_LANE", "MID_LANE", "BOT_LANE"];
    let tower_types = ["OUTER_TURRET", "OUTER_TURRET", "OUTER_TURRET", "INNER_TURRET", "INNER_TURRET", "INNER_TURRET", "BASE_TURRET", "BASE_TURRET", "NEXUS_TURRET"];
    for team_id in [100u32, 200u32] {
        let Some(team) = detail.team_by_id(team_id) else {
            continue;
        };
        let Some(players) = teams_players.get(&team_id) else {
            continue;
        };
        let attacker = players.first().map_or(0, |p| p.participant_id);
        let towers = if is_aram { team.towers.min(3) } else { team.towers };
        for index in 0..towers {
            let timestamp = 330_000 + u64::from(team_id - 100) * 20_000 + u64::from(index) * 95_000;
            if timestamp + 10_000 >= duration_ms {
                continue;
            }
            events.push(TimelineEvent {
                kind: "BUILDING_KILL".to_owned(),
                timestamp,
                killer_id: i64::from(attacker),
                team_id: 300 - team_id,
                building_type: "TOWER_BUILDING".to_owned(),
                lane_type: lane_types[(index as usize) % lane_types.len()].to_owned(),
                tower_type: tower_types.get(index as usize).copied().unwrap_or("OUTER_TURRET").to_owned(),
                ..Default::default()
            });
        }
        let inhibitors = if is_aram { 0 } else { team.inhibitors };
        for index in 0..inhibitors {
            let timestamp = 1_050_000 + u64::from(team_id - 100) * 20_000 + u64::from(index) * 130_000;
            if timestamp + 10_000 >= duration_ms {
                continue;
            }
            events.push(TimelineEvent {
                kind: "BUILDING_KILL".to_owned(),
                timestamp,
                killer_id: i64::from(attacker),
                team_id: 300 - team_id,
                building_type: "INHIBITOR_BUILDING".to_owned(),
                lane_type: lane_types[(index as usize) % lane_types.len()].to_owned(),
                ..Default::default()
            });
        }
    }

    events.sort_by_key(|event| event.timestamp);
    for event in events {
        let index = frames.partition_point(|frame| frame.timestamp <= event.timestamp).saturating_sub(1);
        frames[index].events.push(event);
    }
    for frame in &mut frames {
        frame.events.sort_by_key(|event| event.timestamp);
    }
    MatchTimeline { frames }
}

/// Demo detail for the local account.
pub fn demo_detail(game_id: i64) -> Option<MatchDetail> {
    demo_detail_for(game_id, "demo-puuid")
}

/// "刚刚" / "N 分钟前" / "N 小时前" / "N 天前".
pub fn relative_time(created_ms: i64, now_ms_value: i64) -> String {
    let diff = (now_ms_value - created_ms).max(0);
    let mins = diff / 60_000;
    if mins < 1 {
        "刚刚".to_owned()
    } else if mins < 60 {
        format!("{mins} 分钟前")
    } else if mins < 60 * 24 {
        format!("{} 小时前", mins / 60)
    } else {
        format!("{} 天前", mins / (60 * 24))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_data_is_sane() {
        let matches = demo_matches();
        assert_eq!(matches.len(), 14);
        assert!(matches.iter().any(|m| m.win));
        assert!(matches.iter().any(|m| !m.win));
        assert_eq!(demo_summoner().initial(), "星");
        assert!(matches.iter().all(|m| m.champion_id > 0));
        assert!(matches.iter().any(|m| m.queue == "极地大乱斗"));
        assert!(matches.iter().any(|m| m.queue == "海克斯大乱斗"));
        assert!(matches.iter().all(|m| m.items.iter().any(|&item| item > 0)));
        assert!(matches.iter().all(|m| m.damage > 0 && m.damage_taken > 0 && m.gold > 0));
        assert!(matches.iter().all(|m| m.team_damage > m.damage && m.team_gold > m.gold));
    }

    #[test]
    fn demo_ranked_has_both_queues() {
        let ranked = demo_ranked();
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].queue_label(), "单双排位");
        assert_eq!(ranked[0].rank_name(), "翡翠 I");
        assert_eq!(ranked[1].queue_label(), "灵活组排");
        assert!(ranked.iter().all(|entry| entry.is_ranked()));
    }

    #[test]
    fn demo_detail_has_ten_players() {
        let detail = demo_detail(1_000_000).unwrap();
        assert_eq!(detail.players.len(), 10);
        assert!(detail.players.iter().any(|p| p.is_me));
        assert_eq!(detail.team(true).len() + detail.team(false).len(), 10);
        assert!(demo_detail(42).is_none());
    }

    #[test]
    fn demo_search_and_player_profiles() {
        assert_eq!(demo_search("星籁").len(), 1);
        assert_eq!(demo_search("雾雨#2871").first().map(|s| s.puuid.as_str()), Some("demo-ally-0"));
        assert!(demo_search("不存在的玩家").is_empty());
        assert_eq!(demo_search("").len(), 0);

        let player = demo_player("demo-ally-0").unwrap();
        assert_eq!(player.summoner.display(), "雾雨 #2871");
        assert_eq!(player.ranked[0].rank_name(), "钻石 IV");
        assert_eq!(player.matches.len(), 14);
        assert!(demo_player("nobody").is_none());

        let matches = demo_matches();
        assert!(matches.iter().all(|m| m.opponent_puuids.len() == 5 && m.participant_puuids.len() == 10));
        assert!(matches.iter().flat_map(|m| m.opponent_puuids.iter()).all(|puuid| demo_player_rank(puuid).is_ranked()));
        let detail = demo_detail_for(1_000_000, "demo-ally-0").unwrap();
        assert_eq!(detail.players.len(), 10);
        assert!(detail.players.iter().all(|p| p.rank.as_ref().is_some_and(|rank| rank.is_ranked())));
        assert!(detail.players.iter().any(|p| p.is_me && p.puuid == "demo-ally-0"));
        assert_eq!(detail.players.iter().filter(|p| p.is_me).count(), 1);
        assert_eq!(detail.teams.len(), 2);
        assert!(detail.players.iter().all(|p| p.items.iter().any(|&item| item > 0)));
        assert!(detail.players.iter().all(|p| p.spell1 > 0 && p.spell2 > 0 && p.level > 0));
        assert_eq!(detail.ordered_teams().len(), 2);
    }

    #[test]
    fn demo_timeline_has_events_and_jungler_summary() {
        let classic = demo_detail(1_000_000).unwrap();
        let timeline = demo_timeline_for(&classic);
        assert!(timeline.frames.len() > 10);
        let summary = crate::timeline::summarize(&classic, &timeline);
        assert!(summary.kills > 0);
        assert!(summary.buildings > 0);
        assert!(summary.objectives > 0);
        assert!(!summary.junglers.is_empty(), "classic demo should have junglers");
        assert!(summary.junglers[0].jungle_at_10 >= 10);
        assert!(!summary.junglers[0].zone_strip.is_empty());

        let aram = demo_matches().into_iter().find(|m| m.queue == "极地大乱斗").unwrap();
        let aram_detail = demo_detail(aram.game_id).unwrap();
        let aram_timeline = demo_timeline_for(&aram_detail);
        let aram_summary = crate::timeline::summarize(&aram_detail, &aram_timeline);
        assert!(aram_summary.kills > 0);
        assert!(aram_summary.junglers.is_empty(), "ARAM demo must not invent a jungler");
    }

    #[test]
    fn relative_time_reads_naturally() {
        assert_eq!(relative_time(1000, 1000), "刚刚");
        assert_eq!(relative_time(0, 5 * 60_000), "5 分钟前");
        assert_eq!(relative_time(0, 3 * 3_600_000), "3 小时前");
        assert_eq!(relative_time(0, 2 * 86_400_000), "2 天前");
    }
}
