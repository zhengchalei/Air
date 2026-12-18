//! Champion and profile icons with a local disk cache.
//!
//! While connected to a live client the bytes come from the client's own
//! asset bundle (`/lol-game-data/assets/v1/...`), so no internet is needed.
//! In demo mode the public CommunityDragon mirror is used instead, and if
//! that is unreachable the UI simply keeps its gradient-initial avatars.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use crate::client::LcuClient;

const CDN_BASE: &str = "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1";
const CDN_DATA_BASE: &str = "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default";

fn cdn_client() -> Option<&'static reqwest::blocking::Client> {
    static CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_millis(2_000))
                .timeout(Duration::from_millis(4_000))
                .user_agent("Air/0.1 (+https://github.com/zhengchalei/Air)")
                .build()
                .ok()
        })
        .as_ref()
}

/// Copy a directory tree (used once to carry the old Aria cache into Air).
fn copy_dir_all(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Local cache directory: `%LOCALAPPDATA%\Air\cache`, falling back to temp.
/// On first run after the Aria → Air rename the old cache is copied over so
/// icons, rank cache and query history stay warm.
pub fn cache_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join("Air").join("cache");
    static MIGRATED: OnceLock<()> = OnceLock::new();
    MIGRATED.get_or_init(|| {
        if !dir.exists() {
            let legacy = base.join("Aria").join("cache");
            if legacy.is_dir() && copy_dir_all(&legacy, &dir).is_err() {
                let _ = std::fs::create_dir_all(&dir);
            }
        }
    });
    dir
}

/// Count cached asset files and their combined byte size.
pub fn cache_stats() -> (usize, u64) {
    let Ok(entries) = std::fs::read_dir(cache_dir()) else {
        return (0, 0);
    };
    let mut files = 0usize;
    let mut bytes = 0u64;
    for entry in entries.flatten() {
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                files += 1;
                bytes = bytes.saturating_add(meta.len());
            }
        }
    }
    (files, bytes)
}

/// Remove cached asset files from `cache_dir()`; returns how many files were deleted.
pub fn clear_cache() -> Result<usize, std::io::Error> {
    let dir = cache_dir();
    if !dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    for entry in std::fs::read_dir(&dir)? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if path.is_file() && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn champion_icon_path(champion_id: u32) -> PathBuf {
    cache_dir().join(format!("champion-{champion_id}.png"))
}

pub fn profile_icon_path(icon_id: i64) -> PathBuf {
    cache_dir().join(format!("profile-{icon_id}.jpg"))
}

fn non_empty_file(path: &PathBuf) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.len() > 100)
}

/// Path of an already cached icon, if present.
pub fn existing_champion_icon(champion_id: u32) -> Option<PathBuf> {
    (champion_id > 0).then(|| champion_icon_path(champion_id)).filter(non_empty_file)
}

pub fn existing_profile_icon(icon_id: i64) -> Option<PathBuf> {
    (icon_id > 0).then(|| profile_icon_path(icon_id)).filter(non_empty_file)
}

fn store(path: &PathBuf, bytes: Vec<u8>) -> Option<PathBuf> {
    // Tiny guard against HTML error pages or empty bodies.
    if bytes.len() <= 100 {
        return None;
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    std::fs::write(path, bytes).ok()?;
    Some(path.clone())
}

fn fetch_cdn(url: &str) -> Option<Vec<u8>> {
    let client = cdn_client()?;
    let response = client.get(url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.bytes().ok().map(|b| b.to_vec())
}

/// Make sure the champion icon exists on disk; returns its path when available.
///
/// `lcu` is `Some` while connected to a live client (preferred source).
pub fn ensure_champion_icon(champion_id: u32, lcu: Option<&LcuClient>) -> Option<PathBuf> {
    if champion_id == 0 {
        return None;
    }
    let path = champion_icon_path(champion_id);
    if non_empty_file(&path) {
        return Some(path);
    }
    let from_client = lcu.and_then(|client| client.champion_icon(champion_id).ok());
    if let Some(bytes) = from_client {
        return store(&path, bytes);
    }
    // Only fall back to the public mirror when there is no live client at all;
    // a failing local asset endpoint should not spam the network every pass.
    if lcu.is_some() {
        return None;
    }
    let url = format!("{CDN_BASE}/champion-icons/{champion_id}.png");
    store(&path, fetch_cdn(&url)?)
}

/// Item icons are fetched lazily from the catalog exposed by the client.
pub fn item_icon_path(item_id: u32) -> PathBuf {
    cache_dir().join(format!("item-{item_id}.png"))
}

pub fn spell_icon_path(spell_id: u32) -> PathBuf {
    cache_dir().join(format!("spell-{spell_id}.png"))
}

/// Path of an already cached item icon, if present.
pub fn existing_item_icon(item_id: u32) -> Option<PathBuf> {
    (item_id > 0).then(|| item_icon_path(item_id)).filter(non_empty_file)
}

/// Path of an already cached summoner spell icon, if present.
pub fn existing_spell_icon(spell_id: u32) -> Option<PathBuf> {
    (spell_id > 0).then(|| spell_icon_path(spell_id)).filter(non_empty_file)
}

fn catalog_icon_path(kind: AssetKind, id: u32, lcu: Option<&LcuClient>) -> Option<String> {
    let path = match kind {
        AssetKind::Item => crate::catalogs::items(lcu).get(&id).map(|info| info.icon_path.clone()),
        AssetKind::Spell => crate::catalogs::spells(lcu).get(&id).map(|info| info.icon_path.clone()),
    }?;
    path.starts_with("/lol-game-data/assets/").then_some(path)
}

/// Map a client asset path (/lol-game-data/assets/ASSETS/Items/…) to the
/// public CommunityDragon mirror used when no client is running.
fn cdn_asset_url(icon_path: &str) -> Option<String> {
    let rest = icon_path.strip_prefix("/lol-game-data/assets/")?.to_ascii_lowercase();
    // The mirror keeps the same layout under .../global/default (assets/… for items,
    // data/… for spells), so the client-relative path maps 1:1 — just lowercased.
    Some(format!("{CDN_DATA_BASE}/{rest}"))
}

#[derive(Clone, Copy)]
enum AssetKind {
    Item,
    Spell,
}

fn ensure_catalog_icon(kind: AssetKind, id: u32, lcu: Option<&LcuClient>) -> Option<PathBuf> {
    if id == 0 {
        return None;
    }
    let path = match kind {
        AssetKind::Item => item_icon_path(id),
        AssetKind::Spell => spell_icon_path(id),
    };
    if non_empty_file(&path) {
        return Some(path);
    }
    let icon_path = catalog_icon_path(kind, id, lcu)?;
    let bytes = match lcu {
        Some(client) => client.game_asset(&icon_path).ok()?,
        None => fetch_cdn(&cdn_asset_url(&icon_path)?)?,
    };
    store(&path, bytes)
}

/// Make sure an item icon exists on disk; returns its path when available.
pub fn ensure_item_icon(item_id: u32, lcu: Option<&LcuClient>) -> Option<PathBuf> {
    ensure_catalog_icon(AssetKind::Item, item_id, lcu)
}

/// Make sure a summoner spell icon exists on disk; returns its path when available.
pub fn ensure_spell_icon(spell_id: u32, lcu: Option<&LcuClient>) -> Option<PathBuf> {
    ensure_catalog_icon(AssetKind::Spell, spell_id, lcu)
}

/// Official League client ranked-tier emblem images (same artwork the client
/// uses on the ranked page), mirrored by CommunityDragon's static assets.
const RANK_EMBLEM_CDN_BASE: &str =
    "https://raw.communitydragon.org/latest/plugins/rcp-fe-lol-static-assets/global/default/images/ranked-emblem";
const RANK_TIERS: [&str; 10] = [
    "iron", "bronze", "silver", "gold", "platinum", "emerald", "diamond", "master", "grandmaster", "challenger",
];

fn rank_tier_key(tier: &str) -> Option<&'static str> {
    let key = tier.trim().to_ascii_lowercase();
    RANK_TIERS.iter().copied().find(|known| *known == key)
}

fn rank_emblem_path(tier: &str) -> Option<PathBuf> {
    rank_tier_key(tier).map(|key| cache_dir().join(format!("rank-emblem-{key}.png")))
}

/// Cached path of one tier emblem, if it has already been downloaded.
pub fn existing_rank_emblem(tier: &str) -> Option<PathBuf> {
    rank_emblem_path(tier).filter(non_empty_file)
}

/// Make sure one tier emblem is cached on disk (downloads from the CDN mirror
/// when missing). Returns the cached path when available.
pub fn ensure_rank_emblem(tier: &str) -> Option<PathBuf> {
    let key = rank_tier_key(tier)?;
    let path = rank_emblem_path(key)?;
    if non_empty_file(&path) {
        return Some(path);
    }
    let url = format!("{RANK_EMBLEM_CDN_BASE}/emblem-{key}.png");
    store(&path, fetch_cdn(&url)?)
}

/// Download every missing tier emblem (four at a time). Returns true when at
/// least one new emblem arrived on disk, so the UI can repaint.
pub fn ensure_rank_emblems() -> bool {
    let fetched = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        for chunk in RANK_TIERS.chunks(4) {
            let fetched = &fetched;
            scope.spawn(move || {
                for tier in chunk {
                    let path = match rank_emblem_path(tier) {
                        Some(path) => path,
                        None => continue,
                    };
                    if non_empty_file(&path) {
                        continue;
                    }
                    let url = format!("{RANK_EMBLEM_CDN_BASE}/emblem-{tier}.png");
                    if fetch_cdn(&url).and_then(|bytes| store(&path, bytes)).is_some() {
                        fetched.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            });
        }
    });
    fetched.into_inner()
}

/// Cache path of one 海克斯大乱斗 augment icon. Bumped to `augment-v2-` so
/// icons cached by older builds / test data are ignored and refetched.
pub fn augment_icon_path(augment_id: u32) -> PathBuf {
    cache_dir().join(format!("augment-v2-{augment_id}.png"))
}

/// Path of an already cached augment icon, if present.
pub fn existing_augment_icon(augment_id: u32) -> Option<PathBuf> {
    (augment_id > 0).then(|| augment_icon_path(augment_id)).filter(non_empty_file)
}

/// Make sure an augment icon exists on disk. `icon_path` is the small icon path
/// from `cherry-augments.json` (served by the live client or the CDN mirror).
pub fn ensure_augment_icon(augment_id: u32, icon_path: &str, lcu: Option<&LcuClient>) -> Option<PathBuf> {
    if augment_id == 0 || icon_path.trim().is_empty() {
        return None;
    }
    let path = augment_icon_path(augment_id);
    if non_empty_file(&path) {
        return Some(path);
    }
    let bytes = match lcu {
        Some(client) => client.game_asset(icon_path.trim()).ok()?,
        None => fetch_cdn(&cdn_asset_url(icon_path.trim())?)?,
    };
    store(&path, bytes)
}

fn fnv1a64(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Cache path for an arbitrary client asset icon (reward / loot / event icons).
fn generic_icon_path(icon_path: &str) -> PathBuf {
    let lower = icon_path.to_ascii_lowercase();
    let ext = if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "jpg"
    } else if lower.ends_with(".webp") {
        "webp"
    } else {
        "png"
    };
    cache_dir().join(format!("asset-{:016x}.{ext}", fnv1a64(&lower)))
}

/// Path of an already cached generic client asset icon, if present.
pub fn existing_generic_icon(icon_path: &str) -> Option<PathBuf> {
    let trimmed = icon_path.trim();
    if !trimmed.to_ascii_lowercase().starts_with("/lol-game-data/assets/") {
        return None;
    }
    let path = generic_icon_path(trimmed);
    non_empty_file(&path).then_some(path)
}

/// Make sure a generic client asset icon exists on disk; falls back to the
/// CommunityDragon mirror only when no live client is connected.
pub fn ensure_generic_icon(icon_path: &str, lcu: Option<&LcuClient>) -> Option<PathBuf> {
    let trimmed = icon_path.trim();
    if !trimmed.to_ascii_lowercase().starts_with("/lol-game-data/assets/") {
        return None;
    }
    let path = generic_icon_path(trimmed);
    if non_empty_file(&path) {
        return Some(path);
    }
    let bytes = match lcu {
        Some(client) => client.game_asset(trimmed).ok()?,
        None => fetch_cdn(&cdn_asset_url(trimmed)?)?,
    };
    store(&path, bytes)
}

fn skin_tile_path(skin_id: i64, ext: &str) -> PathBuf {
    cache_dir().join(format!("skin-{skin_id}.{ext}"))
}

/// Path of an already cached champion-select skin / chroma tile.
pub fn existing_skin_tile(skin_id: i64) -> Option<PathBuf> {
    if skin_id <= 0 {
        return None;
    }
    ["jpg", "png"]
        .into_iter()
        .map(|ext| skin_tile_path(skin_id, ext))
        .find(|path| non_empty_file(path))
}

/// Cache a skin tile from the live client's asset bundle
/// (`/lol-game-data/assets/v1/champion-tiles/…`). Only live clients serve
/// these files; callers skip missing tiles gracefully.
pub fn ensure_skin_tile(skin_id: i64, asset_path: &str, lcu: &LcuClient) -> Option<PathBuf> {
    if skin_id <= 0 || asset_path.trim().is_empty() {
        return None;
    }
    if let Some(path) = existing_skin_tile(skin_id) {
        return Some(path);
    }
    let bytes = lcu.game_asset(asset_path.trim()).ok()?;
    let ext = if asset_path.trim().to_ascii_lowercase().ends_with(".png") { "png" } else { "jpg" };
    store(&skin_tile_path(skin_id, ext), bytes)
}

/// Make sure the profile icon exists on disk; returns its path when available.
pub fn ensure_profile_icon(icon_id: i64, lcu: Option<&LcuClient>) -> Option<PathBuf> {
    if icon_id <= 0 {
        return None;
    }
    let path = profile_icon_path(icon_id);
    if non_empty_file(&path) {
        return Some(path);
    }
    let from_client = lcu.and_then(|client| client.profile_icon(icon_id).ok());
    if let Some(bytes) = from_client {
        return store(&path, bytes);
    }
    if lcu.is_some() {
        return None;
    }
    let url = format!("{CDN_BASE}/profile-icons/{icon_id}.jpg");
    store(&path, fetch_cdn(&url)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_ids_have_no_icon() {
        assert!(existing_champion_icon(0).is_none());
        assert!(existing_profile_icon(0).is_none());
        assert!(ensure_champion_icon(0, None).is_none());
    }

    #[test]
    fn skin_tile_paths_are_stable() {
        assert!(existing_skin_tile(0).is_none());
        assert!(existing_skin_tile(-5).is_none());
        let jpg = skin_tile_path(147004, "jpg");
        assert_eq!(jpg.file_name().and_then(|name| name.to_str()), Some("skin-147004.jpg"));
        let png = skin_tile_path(147001, "png");
        assert_eq!(png.file_name().and_then(|name| name.to_str()), Some("skin-147001.png"));
    }

    #[test]
    fn cdn_asset_urls_follow_the_client_layout() {
        let item = cdn_asset_url("/lol-game-data/assets/ASSETS/Items/Icons2D/6655_Mage_T4_LudensTempest.png").unwrap();
        assert_eq!(
            item,
            format!("{CDN_DATA_BASE}/assets/items/icons2d/6655_mage_t4_ludenstempest.png")
        );
        let spell = cdn_asset_url("/lol-game-data/assets/DATA/Spells/Icons2D/Summoner_flash.png").unwrap();
        assert_eq!(spell, format!("{CDN_DATA_BASE}/data/spells/icons2d/summoner_flash.png"));
        assert!(cdn_asset_url("https://example.com/x.png").is_none());
    }

    #[test]
    fn cache_paths_are_stable() {
        assert!(champion_icon_path(147).ends_with("champion-147.png"));
        assert!(profile_icon_path(29).ends_with("profile-29.jpg"));
    }
}
