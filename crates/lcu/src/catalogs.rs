//! Localized metadata for items and summoner spells, used by scoreboard tooltips.
//!
//! A live client serves the Chinese catalog from its own asset bundle
//! (`/lol-game-data/assets/v1/items.json` / `summoner-spells.json`). When no
//! client is connected (demo mode) the same paths are fetched from
//! CommunityDragon's zh_cn mirror and cached on disk. Game markup such as
//! `<mainText>` / `<attention>` / `<br>` is stripped into readable lines.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::client::{IconIndexEntry, LcuClient};
use crate::models::{AugmentInfo, ItemInfo, MatchDetail, SpellInfo};

const ZH_CDN_BASE: &str = "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/zh_cn/v1";
const ITEMS_CACHE_FILE: &str = "catalog-items-v1.json";
const SPELLS_CACHE_FILE: &str = "catalog-spells-v1.json";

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

fn cache_path(name: &str) -> PathBuf {
    crate::assets::cache_dir().join(name)
}

fn read_disk<T: DeserializeOwned>(name: &str) -> Option<T> {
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

/// Turn game markup into readable plain text with one fact per line.
pub fn plain_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' => {
                let mut tag = String::new();
                for t in chars.by_ref() {
                    if t == '>' {
                        break;
                    }
                    tag.push(t);
                }
                let lower = tag.trim().to_ascii_lowercase();
                let name = lower.split_whitespace().next().unwrap_or("");
                if name.starts_with("br") || name == "/p" || name == "/li" || name == "/div" || name == "/tr" {
                    out.push('\n');
                } else if name == "li" {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str("• ");
                }
            }
            '&' => {
                let mut entity = String::new();
                while let Some(&next) = chars.peek() {
                    if next == ';' {
                        chars.next();
                        break;
                    }
                    if entity.len() >= 8 || next == '<' || next == ' ' {
                        break;
                    }
                    entity.push(next);
                    chars.next();
                }
                let decoded = match entity.as_str() {
                    "nbsp" => Some(" "),
                    "amp" => Some("&"),
                    "lt" => Some("<"),
                    "gt" => Some(">"),
                    "quot" => Some("\""),
                    "apos" | "#39" => Some("'"),
                    _ => None,
                };
                match decoded {
                    Some(text) => out.push_str(text),
                    None if !entity.is_empty() => {
                        out.push('&');
                        out.push_str(&entity);
                        out.push(';');
                    }
                    None => out.push('&'),
                }
            }
            '\r' => {}
            other => out.push(other),
        }
    }
    let mut lines: Vec<String> = Vec::new();
    for line in out.lines() {
        let cleaned = line.trim().to_owned();
        if cleaned.is_empty() {
            if !lines.is_empty() && lines.last().is_some_and(|line| !line.is_empty()) {
                lines.push(String::new());
            }
        } else {
            lines.push(cleaned);
        }
    }
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

fn normalize_name(raw: &str) -> String {
    raw.trim().trim_start_matches('【').trim_end_matches('】').trim().to_owned()
}

fn entries_to_items(entries: Vec<IconIndexEntry>) -> HashMap<u32, ItemInfo> {
    let mut out = HashMap::new();
    for entry in entries {
        if entry.id == 0 {
            continue;
        }
        let name = normalize_name(&entry.name);
        if name.is_empty() {
            continue;
        }
        let price_total = entry
            .price_total
            .or(entry.price)
            .filter(|price| *price > 0)
            .map_or(0, |price| u32::try_from(price).unwrap_or(0));
        let description = plain_text(&entry.description);
        out.insert(
            entry.id,
            ItemInfo {
                id: entry.id,
                name,
                description,
                price_total,
                icon_path: entry.icon_path.trim().to_owned(),
            },
        );
    }
    out
}

fn entries_to_spells(entries: Vec<IconIndexEntry>) -> HashMap<u32, SpellInfo> {
    let mut out = HashMap::new();
    for entry in entries {
        if entry.id == 0 {
            continue;
        }
        let name = normalize_name(&entry.name);
        if name.is_empty() {
            continue;
        }
        let cooldown = entry
            .cooldown
            .filter(|value| value.is_finite() && *value > 0.0)
            .map_or(0, |value| value.round() as u32);
        let description = plain_text(&entry.description);
        out.insert(
            entry.id,
            SpellInfo {
                id: entry.id,
                name,
                description,
                cooldown,
                icon_path: entry.icon_path.trim().to_owned(),
            },
        );
    }
    out
}

fn fetch_zh_entries(file_name: &str) -> Option<Vec<IconIndexEntry>> {
    let url = format!("{ZH_CDN_BASE}/{file_name}");
    let response = http()?.get(url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.json::<Vec<IconIndexEntry>>().ok()
}

static ITEMS_CACHE: OnceLock<Mutex<Option<Arc<HashMap<u32, ItemInfo>>>>> = OnceLock::new();
static SPELLS_CACHE: OnceLock<Mutex<Option<Arc<HashMap<u32, SpellInfo>>>>> = OnceLock::new();

/// Non-blocking lookup of a cached item description for UI tooltips.
pub fn cached_item(id: u32) -> Option<ItemInfo> {
    let guard = ITEMS_CACHE.get()?.try_lock().ok()?;
    guard.as_ref()?.get(&id).cloned()
}

/// Non-blocking lookup of a cached summoner spell description for UI tooltips.
pub fn cached_spell(id: u32) -> Option<SpellInfo> {
    let guard = SPELLS_CACHE.get()?.try_lock().ok()?;
    guard.as_ref()?.get(&id).cloned()
}

/// Complete item catalog (id → metadata). Never blocks twice: the first call
/// fills an in-process cache; the result is also persisted to the cache dir.
pub fn items(lcu: Option<&LcuClient>) -> Arc<HashMap<u32, ItemInfo>> {
    let mut guard = ITEMS_CACHE.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|error| error.into_inner());
    if let Some(map) = guard.as_ref() {
        return map.clone();
    }
    let from_client = lcu
        .and_then(|client| client.items_index().ok())
        .map(entries_to_items)
        .filter(|map| !map.is_empty());
    let map = if let Some(map) = from_client {
        write_disk(ITEMS_CACHE_FILE, &map);
        map
    } else if let Some(map) = read_disk::<HashMap<u32, ItemInfo>>(ITEMS_CACHE_FILE).filter(|map| !map.is_empty()) {
        map
    } else if let Some(map) = fetch_zh_entries("items.json").map(entries_to_items).filter(|map| !map.is_empty()) {
        write_disk(ITEMS_CACHE_FILE, &map);
        map
    } else {
        HashMap::new()
    };
    let arc = Arc::new(map);
    *guard = Some(arc.clone());
    arc
}

/// Complete summoner-spell catalog (id → metadata).
pub fn spells(lcu: Option<&LcuClient>) -> Arc<HashMap<u32, SpellInfo>> {
    let mut guard = SPELLS_CACHE.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|error| error.into_inner());
    if let Some(map) = guard.as_ref() {
        return map.clone();
    }
    let from_client = lcu
        .and_then(|client| client.summoner_spells_index().ok())
        .map(entries_to_spells)
        .filter(|map| !map.is_empty());
    let map = if let Some(map) = from_client {
        write_disk(SPELLS_CACHE_FILE, &map);
        map
    } else if let Some(map) = read_disk::<HashMap<u32, SpellInfo>>(SPELLS_CACHE_FILE).filter(|map| !map.is_empty()) {
        map
    } else if let Some(map) = fetch_zh_entries("summoner-spells.json").map(entries_to_spells).filter(|map| !map.is_empty()) {
        write_disk(SPELLS_CACHE_FILE, &map);
        map
    } else {
        HashMap::new()
    };
    let arc = Arc::new(map);
    *guard = Some(arc.clone());
    arc
}

/// Attach the item / spell / augment metadata used by one match detail.
pub fn enrich_detail(detail: &mut MatchDetail, lcu: Option<&LcuClient>) {
    let item_catalog = items(lcu);
    let spell_catalog = spells(lcu);
    let mut used_items: Vec<u32> = Vec::new();
    let mut used_spells: Vec<u32> = Vec::new();
    let mut used_augments: Vec<u32> = Vec::new();
    for player in &detail.players {
        for &id in &player.items {
            if id > 0 && !used_items.contains(&id) {
                used_items.push(id);
            }
        }
        for id in [player.spell1, player.spell2] {
            if id > 0 && !used_spells.contains(&id) {
                used_spells.push(id);
            }
        }
        for &id in &player.augments {
            if id > 0 && !used_augments.contains(&id) {
                used_augments.push(id);
            }
        }
    }
    for id in used_items {
        if !detail.item_catalog.contains_key(&id) {
            if let Some(info) = item_catalog.get(&id) {
                detail.item_catalog.insert(id, info.clone());
            }
        }
    }
    for id in used_spells {
        if !detail.spell_catalog.contains_key(&id) {
            if let Some(info) = spell_catalog.get(&id) {
                detail.spell_catalog.insert(id, info.clone());
            }
        }
    }
    for id in used_augments {
        let meta = crate::balance::augment_meta(id);
        let entry: &mut AugmentInfo = detail.augment_catalog.entry(id).or_insert_with(|| AugmentInfo {
            id,
            name: meta.as_ref().map_or_else(|| format!("海克斯 {id}"), |meta| meta.name.clone()),
            rarity: String::new(),
            icon_path: String::new(),
            description: String::new(),
        });
        if meta.is_some() && (entry.name.trim().is_empty() || entry.name.starts_with("海克斯 ")) {
            if let Some(meta) = &meta {
                if !meta.name.trim().is_empty() {
                    entry.name = meta.name.clone();
                }
            }
        }
        if entry.description.trim().is_empty() {
            if let Some(meta) = &meta {
                entry.description = meta.description.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_strips_markup_and_keeps_lines() {
        let raw = "<mainText><stats><attention> 100</attention> 法术强度<br><attention> 15</attention> 技能急速</stats><br><br><passive>回响</passive><br>造成 <magicDamage>额外魔法伤害</magicDamage>。</mainText>";
        assert_eq!(
            plain_text(raw),
            "100 法术强度\n15 技能急速\n\n回响\n造成 额外魔法伤害。"
        );
    }

    #[test]
    fn plain_text_handles_lists_and_entities() {
        let raw = "<li>第一项 &amp; 第二项</li><li>另一项&nbsp;内容</li>";
        assert_eq!(plain_text(raw), "• 第一项 & 第二项\n• 另一项 内容");
    }

    #[test]
    fn catalog_entries_convert_to_item_and_spell_metadata() {
        let entries = vec![
            IconIndexEntry {
                id: 6655,
                name: " 卢登的回声 ".into(),
                description: "<mainText><attention>100</attention>法术强度<br>造成额外伤害</mainText>".into(),
                icon_path: "/lol-game-data/assets/ASSETS/Items/Icons2D/6655.png".into(),
                price: Some(450),
                price_total: Some(2750),
                cooldown: None,
            },
            IconIndexEntry { id: 0, name: "无效".into(), ..Default::default() },
        ];
        let items = entries_to_items(entries);
        assert_eq!(items.len(), 1);
        let item = &items[&6655];
        assert_eq!(item.name, "卢登的回声");
        assert_eq!(item.price_total, 2750);
        assert_eq!(item.description, "100法术强度\n造成额外伤害");

        let spells = entries_to_spells(vec![IconIndexEntry {
            id: 4,
            name: "闪现".into(),
            description: "传送一小段距离。".into(),
            icon_path: "/lol-game-data/assets/DATA/Spells/Icons2D/Summoner_flash.png".into(),
            price: None,
            price_total: None,
            cooldown: Some(300.0),
        }]);
        let spell = &spells[&4];
        assert_eq!(spell.name, "闪现");
        assert_eq!(spell.cooldown, 300);
        assert_eq!(spell.description, "传送一小段距离。");
    }
}
