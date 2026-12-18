//! Per-champion mode balance data shown during ARAM / 海克斯大乱斗 champion select.
//!
//! * 极地大乱斗 (ARAM): Meraki Analytics' static CDN carries Riot's ARAM stat
//!   modifiers (`aramDamageDealt`, `aramDamageTaken`, …) in every champion file.
//! * 海克斯大乱斗 (KIWI / RESG): the community RESG data mirror publishes a
//!   champion tier list + win rates, per-champion `bb` adjustments and augment
//!   descriptions. All requests are plain read-only GETs and every response is
//!   cached on disk so the mini window keeps working offline after the first load.
//!
//! Both sources are third-party data and are labelled as such in the UI; they
//! are not official Riot or Tencent balance announcements.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::catalogs::plain_text;

const RESG_BASE: &str = "https://cdn.resg.top/api/v1";
const MERAKI_CHAMPION_BASE: &str = "https://cdn.merakianalytics.com/riot/lol/resources/latest/en-US/champions";
const RESG_CACHE_FILE: &str = "resg-meta-v1.json";
const RESG_META_TTL_SECS: u64 = 24 * 3600;
const ARAM_CACHE_TTL_SECS: u64 = 7 * 24 * 3600;

/// Which mode's balance table applies to the current champion select.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BalanceMode {
    Aram,
    HexAram,
}

impl BalanceMode {
    pub fn key(self) -> &'static str {
        match self {
            Self::Aram => "aram",
            Self::HexAram => "hex_aram",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Aram => "极地大乱斗",
            Self::HexAram => "海克斯大乱斗",
        }
    }

    pub fn source(self) -> &'static str {
        match self {
            Self::Aram => "Meraki Analytics",
            Self::HexAram => "RESG",
        }
    }
}

/// One stat modifier: label (造成伤害), signed display (-10% / +20) and effect.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BalanceValue {
    pub label: String,
    pub display: String,
    /// "buff" | "nerf" | "neutral"
    pub effect: String,
}

impl BalanceValue {
    pub fn is_buff(&self) -> bool {
        self.effect == "buff"
    }

    pub fn is_nerf(&self) -> bool {
        self.effect == "nerf"
    }

    /// "造成伤害 -10%" / "技能急速 +20".
    pub fn text(&self) -> String {
        format!("{} {}", self.label, self.display)
    }
}

/// Balance summary for one champion in one mode.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChampionBalance {
    /// BalanceMode::key(): "aram" or "hex_aram".
    pub mode: String,
    pub source: String,
    pub version: String,
    /// RESG tier (T0–T5); empty for regular ARAM.
    #[serde(default)]
    pub tier: String,
    /// Win rate in percent (e.g. 51.5); None when the source has no win rate.
    #[serde(default)]
    pub win_rate: Option<f32>,
    #[serde(default)]
    pub adjustments: Vec<BalanceValue>,
    /// "ok" (adjustments found) | "none" (source lists no adjustment) |
    /// "unavailable" (network/parse failure and no cache).
    pub status: String,
}

impl ChampionBalance {
    fn unavailable(mode: BalanceMode, version: String) -> Self {
        Self {
            mode: mode.key().to_owned(),
            source: mode.source().to_owned(),
            version,
            tier: String::new(),
            win_rate: None,
            adjustments: Vec::new(),
            status: "unavailable".to_owned(),
        }
    }

    pub fn adjustments_available(&self) -> bool {
        self.status != "unavailable"
    }

    pub fn has_rank(&self) -> bool {
        !self.tier.trim().is_empty() || self.win_rate.is_some()
    }

    pub fn buff_count(&self) -> usize {
        self.adjustments.iter().filter(|value| value.is_buff()).count()
    }

    pub fn nerf_count(&self) -> usize {
        self.adjustments.iter().filter(|value| value.is_nerf()).count()
    }
}

/// One augment description from RESG (also shown in match-detail tooltips).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AugmentMeta {
    pub id: u32,
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub tier: String,
    #[serde(default)]
    pub win_rate: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct KiwiChampion {
    name: String,
    tier: String,
    win_rate: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ResgCache {
    fetched_at: u64,
    version: String,
    champions: HashMap<u32, KiwiChampion>,
    augments: HashMap<u32, AugmentMeta>,
}

fn http() -> Option<&'static reqwest::blocking::Client> {
    static CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_millis(1_500))
                .timeout(Duration::from_millis(6_000))
                .user_agent("Air/0.1 (+https://github.com/)")
                .build()
                .ok()
        })
        .as_ref()
}

fn get_text(url: &str) -> Option<String> {
    let response = http()?.get(url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.text().ok()
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |duration| duration.as_secs())
}

fn cache_path(name: &str) -> std::path::PathBuf {
    crate::assets::cache_dir().join(name)
}

fn read_disk<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    let bytes = std::fs::read(cache_path(name)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_disk<T: Serialize>(name: &str, value: &T) {
    let path = cache_path(name);
    let Ok(bytes) = serde_json::to_vec(value) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, bytes);
}

fn is_fresh(fetched_at: u64, ttl_secs: u64) -> bool {
    fetched_at > 0 && unix_now().saturating_sub(fetched_at) <= ttl_secs
}

/// Strip RESG's `export default` wrapper and trailing semicolon.
fn strip_export_default(text: &str) -> &str {
    let trimmed = text.trim().trim_start_matches('\u{feff}').trim_start();
    let rest = trimmed.strip_prefix("export default").map(str::trim_start).unwrap_or(trimmed);
    rest.trim_end().trim_end_matches(';').trim_end()
}

fn order(label: &str) -> u8 {
    match label {
        "造成伤害" => 0,
        "承受伤害" => 1,
        "治疗效果" => 2,
        "护盾效果" => 3,
        "技能急速" => 4,
        "韧性" => 5,
        "攻击速度" => 6,
        "施法资源回复" => 7,
        _ => 99,
    }
}

fn sort_adjustments(values: &mut Vec<BalanceValue>) {
    values.sort_by_key(|value| order(&value.label));
}

fn format_signed_pct(delta: f32) -> String {
    let rounded = (delta * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 0.05 {
        format!("{:+.0}%", rounded)
    } else {
        format!("{:+.1}%", rounded)
    }
}

fn format_signed_num(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 0.05 {
        format!("{:+.0}", rounded)
    } else {
        format!("{:+.1}", rounded)
    }
}

fn effect_from_delta(delta: f32, inverted: bool) -> &'static str {
    if delta.abs() < 0.05 {
        return "neutral";
    }
    let beneficial = if inverted { delta < 0.0 } else { delta > 0.0 };
    if beneficial { "buff" } else { "nerf" }
}

fn parse_resg_versions(text: &str) -> Result<Vec<String>, serde_json::Error> {
    let value: Value = serde_json::from_str(strip_export_default(text))?;
    Ok(value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("version").and_then(Value::as_str).map(str::to_owned))
                .filter(|version| !version.trim().is_empty())
                .collect()
        })
        .unwrap_or_default())
}

fn parse_resg_champions(value: &Value) -> HashMap<u32, KiwiChampion> {
    let mut out = HashMap::new();
    let Some(items) = value.get("items").and_then(Value::as_array) else {
        return out;
    };
    for item in items {
        let Some(id) = item.get("id").and_then(Value::as_u64).and_then(|id| u32::try_from(id).ok()) else {
            continue;
        };
        if id == 0 {
            continue;
        }
        // RESG stores the champion title in "name" and the champion name in "title".
        let name = item
            .get("title")
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .or_else(|| item.get("name").and_then(Value::as_str))
            .unwrap_or("")
            .trim()
            .to_owned();
        let tier = item.get("tier").and_then(Value::as_str).unwrap_or("").trim().to_owned();
        let win_rate = item
            .get("wr")
            .and_then(Value::as_f64)
            .filter(|wr| wr.is_finite() && *wr > 0.0)
            .map(|wr| (wr * 100.0) as f32);
        out.insert(id, KiwiChampion { name, tier, win_rate });
    }
    out
}

fn parse_resg_augments(value: &Value) -> HashMap<u32, AugmentMeta> {
    let mut out = HashMap::new();
    let Some(items) = value.get("items").and_then(Value::as_array) else {
        return out;
    };
    for item in items {
        let Some(id) = item.get("id").and_then(Value::as_u64).and_then(|id| u32::try_from(id).ok()) else {
            continue;
        };
        if id == 0 {
            continue;
        }
        let name = item.get("name").and_then(Value::as_str).unwrap_or("").trim().to_owned();
        let description = plain_text(item.get("description").and_then(Value::as_str).unwrap_or(""));
        let tier = item.get("tier").and_then(Value::as_str).unwrap_or("").trim().to_owned();
        let win_rate = item
            .get("wr")
            .and_then(Value::as_f64)
            .filter(|wr| wr.is_finite() && *wr > 0.0)
            .map(|wr| (wr * 100.0) as f32);
        out.insert(id, AugmentMeta { id, name, description, tier, win_rate });
    }
    out
}

fn parse_resg_cache(version: String, champions: HashMap<u32, KiwiChampion>, augments: HashMap<u32, AugmentMeta>) -> ResgCache {
    ResgCache { fetched_at: unix_now(), version, champions, augments }
}

fn fetch_resg_cache(previous: Option<&ResgCache>) -> Option<ResgCache> {
    let versions_text = get_text(&format!("{RESG_BASE}/versions.js"))?;
    let versions = parse_resg_versions(&versions_text).ok()?;
    let version = versions.into_iter().next()?;
    let champions_text = get_text(&format!("{RESG_BASE}/versions/{version}/champions.js"))?;
    let champions_value: Value = serde_json::from_str(strip_export_default(&champions_text)).ok()?;
    let champions = parse_resg_champions(&champions_value);
    if champions.is_empty() {
        return None;
    }
    let augments = get_text(&format!("{RESG_BASE}/versions/{version}/augments.js"))
        .and_then(|text| serde_json::from_str::<Value>(strip_export_default(&text)).ok())
        .map(|value| parse_resg_augments(&value))
        .filter(|augments| !augments.is_empty())
        .or_else(|| previous.filter(|cache| cache.version == version).map(|cache| cache.augments.clone()))
        .unwrap_or_default();
    Some(parse_resg_cache(version, champions, augments))
}

fn resg_cache() -> Option<Arc<ResgCache>> {
    static CACHE: OnceLock<Mutex<Option<Arc<ResgCache>>>> = OnceLock::new();
    let mut guard = CACHE.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|error| error.into_inner());
    if let Some(cache) = guard.as_ref() {
        return Some(cache.clone());
    }
    let disk = read_disk::<ResgCache>(RESG_CACHE_FILE).filter(|cache| !cache.version.is_empty() && !cache.champions.is_empty());
    let cache = if let Some(fresh) = disk.as_ref().filter(|cache| is_fresh(cache.fetched_at, RESG_META_TTL_SECS)) {
        Arc::new(fresh.clone())
    } else {
        match fetch_resg_cache(disk.as_ref()) {
            Some(fetched) => {
                write_disk(RESG_CACHE_FILE, &fetched);
                Arc::new(fetched)
            }
            None => Arc::new(disk?),
        }
    };
    *guard = Some(cache.clone());
    Some(cache)
}

/// Description / name lookup for a 海克斯 augment id (from the RESG list).
pub fn augment_meta(id: u32) -> Option<AugmentMeta> {
    resg_cache()?.augments.get(&id).cloned()
}

fn resg_bb(version: &str, champion_id: u32) -> Option<BTreeMap<String, Value>> {
    static CACHE: OnceLock<Mutex<HashMap<String, BTreeMap<String, Value>>>> = OnceLock::new();
    let key = format!("{version}:{champion_id}");
    let mut guard = CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|error| error.into_inner());
    if let Some(map) = guard.get(&key) {
        return Some(map.clone());
    }
    let file = format!("resg-bb-{version}-{champion_id}.json");
    if let Some(map) = read_disk::<BTreeMap<String, Value>>(&file) {
        guard.insert(key, map.clone());
        return Some(map);
    }
    let url = format!("{RESG_BASE}/versions/{version}/champions/{champion_id}.js");
    let text = get_text(&url)?;
    let value: Value = serde_json::from_str(strip_export_default(&text)).ok()?;
    let map: BTreeMap<String, Value> = value
        .get("bb")
        .and_then(Value::as_object)
        .map(|object| object.iter().map(|(label, value)| (label.clone(), value.clone())).collect())
        .unwrap_or_default();
    write_disk(&file, &map);
    guard.insert(key, map.clone());
    Some(map)
}

fn classify_resg_value(label: &str, value: &Value) -> Option<BalanceValue> {
    let raw = match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    if raw.is_empty() {
        return None;
    }
    let known = matches!(label, "造成伤害" | "承受伤害" | "治疗效果" | "护盾效果" | "技能急速" | "韧性" | "攻击速度" | "施法资源回复");
    if !known {
        // Keep unfamiliar fields verbatim without guessing a buff/nerf direction.
        return Some(BalanceValue { label: label.to_owned(), display: raw, effect: "neutral".to_owned() });
    }
    let normalized = raw.replace('−', "-");
    let signed = normalized.starts_with('+') || normalized.starts_with('-');
    let numeric = normalized
        .trim_start_matches('+')
        .trim_start_matches('-')
        .trim_end_matches('%')
        .trim()
        .parse::<f32>()
        .ok()?;
    if signed {
        let delta = if normalized.starts_with('-') { -numeric.abs() } else { numeric.abs() };
        if delta.abs() < 0.05 {
            return None;
        }
        let display = if normalized.ends_with('%') {
            format_signed_pct(delta)
        } else {
            format_signed_num(delta)
        };
        let effect = if delta > 0.0 { "buff" } else { "nerf" };
        return Some(BalanceValue { label: label.to_owned(), display, effect: effect.to_owned() });
    }
    if normalized.ends_with('%') {
        let delta = numeric - 100.0;
        if delta.abs() < 0.05 {
            return None;
        }
        let display = format_signed_pct(delta);
        let inverted = label.contains("承受伤害");
        let effect = effect_from_delta(delta, inverted);
        return Some(BalanceValue { label: label.to_owned(), display, effect: effect.to_owned() });
    }
    if numeric.abs() < 0.05 {
        return None;
    }
    let display = format_signed_num(numeric);
    let inverted = label.contains("承受伤害");
    let effect = effect_from_delta(numeric, inverted);
    Some(BalanceValue { label: label.to_owned(), display, effect: effect.to_owned() })
}

fn resg_adjustments(bb: &BTreeMap<String, Value>) -> Vec<BalanceValue> {
    let mut out: Vec<BalanceValue> = bb.iter().filter_map(|(label, value)| classify_resg_value(label, value)).collect();
    sort_adjustments(&mut out);
    out
}

/// Balance for one champion in 海克斯大乱斗: RESG tier / win rate + `bb` adjustments.
pub fn hex_champion_balance(champion_id: u32) -> ChampionBalance {
    let Some(cache) = resg_cache() else {
        return ChampionBalance::unavailable(BalanceMode::HexAram, String::new());
    };
    let champion = cache.champions.get(&champion_id);
    let mut out = ChampionBalance {
        mode: BalanceMode::HexAram.key().to_owned(),
        source: BalanceMode::HexAram.source().to_owned(),
        version: cache.version.clone(),
        tier: champion.map(|c| c.tier.clone()).unwrap_or_default(),
        win_rate: champion.and_then(|c| c.win_rate),
        adjustments: Vec::new(),
        status: "unavailable".to_owned(),
    };
    match resg_bb(&cache.version, champion_id) {
        Some(bb) => {
            out.adjustments = resg_adjustments(&bb);
            out.status = if out.adjustments.is_empty() { "none".to_owned() } else { "ok".to_owned() };
        }
        None => {
            // Keep the tier / win rate if the tier list loaded; adjustments stay empty.
        }
    }
    out
}

fn aram_adjustments(stats: &Value) -> Vec<BalanceValue> {
    let flat = |key: &str| stats.get(key).and_then(|entry| entry.get("flat")).and_then(Value::as_f64).map(|value| value as f32);
    let mut out: Vec<BalanceValue> = Vec::new();
    let multipliers: [(&str, &str, bool); 7] = [
        ("aramDamageDealt", "造成伤害", false),
        ("aramDamageTaken", "承受伤害", true),
        ("aramHealing", "治疗效果", false),
        ("aramShielding", "护盾效果", false),
        ("aramTenacity", "韧性", false),
        ("aramAttackSpeed", "攻击速度", false),
        ("aramEnergyRegen", "施法资源回复", false),
    ];
    for (key, label, inverted) in multipliers {
        let Some(value) = flat(key) else {
            continue;
        };
        if !value.is_finite() {
            continue;
        }
        let delta = (value - 1.0) * 100.0;
        if delta.abs() < 0.05 {
            continue;
        }
        out.push(BalanceValue {
            label: label.to_owned(),
            display: format_signed_pct(delta),
            effect: effect_from_delta(delta, inverted).to_owned(),
        });
    }
    if let Some(value) = flat("aramAbilityHaste") {
        if value.is_finite() && value.abs() >= 2.0 {
            let rounded = value.round();
            if rounded != 0.0 {
                out.push(BalanceValue {
                    label: "技能急速".to_owned(),
                    display: format_signed_num(rounded),
                    effect: if rounded > 0.0 { "buff" } else { "nerf" }.to_owned(),
                });
            }
        }
    }
    sort_adjustments(&mut out);
    out
}

fn parse_meraki_aram_balance(body: &str) -> Option<ChampionBalance> {
    let value: Value = serde_json::from_str(body).ok()?;
    let stats = value.get("stats")?;
    let adjustments = aram_adjustments(stats);
    Some(ChampionBalance {
        mode: BalanceMode::Aram.key().to_owned(),
        source: BalanceMode::Aram.source().to_owned(),
        version: "latest".to_owned(),
        tier: String::new(),
        win_rate: None,
        status: if adjustments.is_empty() { "none".to_owned() } else { "ok".to_owned() },
        adjustments,
    })
}

fn aram_cache_name(alias: &str) -> Option<String> {
    let safe: String = alias
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    (!safe.is_empty()).then(|| format!("aram-meraki-{}.json", safe.to_ascii_lowercase()))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AramCacheFile {
    fetched_at: u64,
    balance: ChampionBalance,
}

/// Regular 极地大乱斗 balance (Meraki CDN) for one champion alias (e.g. "Seraphine").
pub fn aram_champion_balance(alias: &str) -> ChampionBalance {
    let alias = alias.trim();
    let Some(file_name) = aram_cache_name(alias) else {
        return ChampionBalance::unavailable(BalanceMode::Aram, "latest".to_owned());
    };
    static CACHE: OnceLock<Mutex<HashMap<String, ChampionBalance>>> = OnceLock::new();
    let mut guard = CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|error| error.into_inner());
    if let Some(cached) = guard.get(alias) {
        return cached.clone();
    }
    let disk = read_disk::<AramCacheFile>(&file_name);
    if let Some(fresh) = disk.as_ref().filter(|cache| is_fresh(cache.fetched_at, ARAM_CACHE_TTL_SECS)) {
        guard.insert(alias.to_owned(), fresh.balance.clone());
        return fresh.balance.clone();
    }
    let url = format!("{MERAKI_CHAMPION_BASE}/{alias}.json");
    let fetched = get_text(&url).and_then(|body| parse_meraki_aram_balance(&body));
    let balance = match fetched {
        Some(balance) => {
            write_disk(&file_name, &AramCacheFile { fetched_at: unix_now(), balance: balance.clone() });
            balance
        }
        None => match disk {
            Some(cache) => cache.balance,
            None => ChampionBalance::unavailable(BalanceMode::Aram, "latest".to_owned()),
        },
    };
    guard.insert(alias.to_owned(), balance.clone());
    balance
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bb(entries: &[(&str, Value)]) -> BTreeMap<String, Value> {
        entries.iter().map(|(label, value)| ((*label).to_owned(), value.clone())).collect()
    }

    #[test]
    fn resg_versions_and_champions_parse() {
        let versions = parse_resg_versions("export default [{\"version\":\"16.24\",\"collectedAt\":\"2026-12-16\"}]").unwrap();
        assert_eq!(versions, vec!["16.24".to_owned()]);
        let value: Value = serde_json::from_str(
            r#"{"items":[{"id":147,"name":"星籁歌姬","title":"萨勒芬妮","wr":0.5151,"tier":"T2"},{"id":23,"name":"蛮族之王","title":"泰达米尔","wr":0.5049,"tier":"T1"}]}"#,
        )
        .unwrap();
        let champions = parse_resg_champions(&value);
        assert_eq!(champions[&147].name, "萨勒芬妮");
        assert_eq!(champions[&147].tier, "T2");
        assert!((champions[&147].win_rate.unwrap() - 51.51).abs() < 0.01);
        assert_eq!(champions[&23].tier, "T1");
    }

    #[test]
    fn resg_augment_descriptions_strip_markup() {
        let value: Value = serde_json::from_str(
            r#"{"items":[{"id":1048,"name":"珠光护手","description":"你的技能可以造成<crit>暴击</crit>。<br><br>获得<crit>暴击几率</crit>。","tier":"T3","wr":0.4888}]}"#,
        )
        .unwrap();
        let augments = parse_resg_augments(&value);
        let augment = &augments[&1048];
        assert_eq!(augment.name, "珠光护手");
        assert_eq!(augment.description, "你的技能可以造成暴击。\n\n获得暴击几率。");
        assert_eq!(augment.tier, "T3");
        assert!((augment.win_rate.unwrap() - 48.88).abs() < 0.01);
    }

    #[test]
    fn resg_adjustments_classify_buffs_and_nerfs() {
        // 萨勒芬妮: all nerfs.
        let seraphine = resg_adjustments(&bb(&[
            ("护盾效果", Value::String("80%".into())),
            ("治疗效果", Value::String("80%".into())),
            ("造成伤害", Value::String("90%".into())),
        ]));
        assert_eq!(seraphine.len(), 3);
        assert_eq!(seraphine[0].label, "造成伤害");
        assert_eq!(seraphine[0].display, "-10%");
        assert_eq!(seraphine[0].effect, "nerf");
        assert_eq!(seraphine[2].label, "护盾效果");
        assert_eq!(seraphine[2].display, "-20%");
        assert_eq!(seraphine[2].effect, "nerf");

        // 泰达米尔: takes 10% less damage, heals more and deals more → all buffs.
        let tryndamere = resg_adjustments(&bb(&[
            ("承受伤害", Value::String("90%".into())),
            ("治疗效果", Value::String("120%".into())),
            ("造成伤害", Value::String("110%".into())),
        ]));
        assert!(tryndamere.iter().all(BalanceValue::is_buff), "{tryndamere:?}");
        assert_eq!(tryndamere[0].display, "+10%");
        assert_eq!(tryndamere[1].display, "-10%");

        // 卢锡安: flat tenacity / ability haste numbers.
        let lucian = resg_adjustments(&bb(&[
            ("韧性", Value::from(20)),
            ("承受伤害", Value::String("95%".into())),
            ("技能急速", Value::from(10)),
        ]));
        assert_eq!(lucian.len(), 3);
        assert!(lucian.iter().all(BalanceValue::is_buff));
        assert_eq!(lucian.iter().find(|value| value.label == "技能急速").unwrap().display, "+10");
        assert_eq!(lucian.iter().find(|value| value.label == "韧性").unwrap().display, "+20");

        // Signed attack speed growth and an unknown field kept verbatim.
        let signed = classify_resg_value("攻击速度", &Value::String("+2.5%".into())).unwrap();
        assert_eq!(signed.display, "+2.5%");
        assert_eq!(signed.effect, "buff");
        let unknown = classify_resg_value("特殊规则", &Value::String("只在极地生效".into())).unwrap();
        assert_eq!(unknown.display, "只在极地生效");
        assert_eq!(unknown.effect, "neutral");
    }

    #[test]
    fn meraki_aram_adjustments_classify() {
        let seraphine: Value = serde_json::from_str(
            r#"{"stats":{"aramDamageTaken":{"flat":1.2},"aramDamageDealt":{"flat":0.9},"aramHealing":{"flat":0.8},"aramShielding":{"flat":0.8},"aramTenacity":{"flat":1.0},"aramAbilityHaste":{"flat":-20.0},"aramAttackSpeed":{"flat":1.0},"aramEnergyRegen":{"flat":1.0}}}"#,
        )
        .unwrap();
        let values = aram_adjustments(&seraphine["stats"]);
        assert_eq!(values.len(), 5);
        let damage = values.iter().find(|value| value.label == "造成伤害").unwrap();
        assert_eq!((damage.display.as_str(), damage.effect.as_str()), ("-10%", "nerf"));
        let taken = values.iter().find(|value| value.label == "承受伤害").unwrap();
        assert_eq!((taken.display.as_str(), taken.effect.as_str()), ("+20%", "nerf"));
        let haste = values.iter().find(|value| value.label == "技能急速").unwrap();
        assert_eq!((haste.display.as_str(), haste.effect.as_str()), ("-20", "nerf"));
        assert!(values.iter().all(BalanceValue::is_nerf), "{values:?}");

        let tryndamere: Value = serde_json::from_str(
            r#"{"stats":{"aramDamageTaken":{"flat":0.9},"aramDamageDealt":{"flat":1.1},"aramHealing":{"flat":1.2},"aramShielding":{"flat":1.0},"aramTenacity":{"flat":1.0},"aramAbilityHaste":{"flat":1.0},"aramAttackSpeed":{"flat":1.0},"aramEnergyRegen":{"flat":1.0}}}"#,
        )
        .unwrap();
        let buffs = aram_adjustments(&tryndamere["stats"]);
        assert_eq!(buffs.len(), 3);
        assert!(buffs.iter().all(BalanceValue::is_buff), "{buffs:?}");
        let taken = buffs.iter().find(|value| value.label == "承受伤害").unwrap();
        assert_eq!((taken.display.as_str(), taken.effect.as_str()), ("-10%", "buff"));
    }

    #[test]
    fn aram_alias_cache_names_are_sanitized() {
        assert_eq!(aram_cache_name("Seraphine").as_deref(), Some("aram-meraki-seraphine.json"));
        assert_eq!(aram_cache_name("MonkeyKing").as_deref(), Some("aram-meraki-monkeyking.json"));
        assert_eq!(aram_cache_name("   "), None);
        assert_eq!(aram_cache_name("../evil").as_deref(), Some("aram-meraki-evil.json"));
    }
}
