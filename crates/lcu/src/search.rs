//! Player search: turn a name, Riot ID or PUUID into a summoner on the
//! current server.
//!
//! * `PUUID` queries go straight to the LCU.
//! * `名称#标签` is an exact Riot ID lookup through the Riot Client, then an
//!   LCU profile fetch to confirm the account belongs to this server. When the
//!   Riot Client is not reachable the LCU's own alias lookup is tried instead.
//! * A bare name is a fuzzy lookup: the Riot Client returns matching aliases
//!   across every region, and the LCU filters them down to this server.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::client::{LcuClient, LcuError};
use crate::models::Summoner;
use crate::rc::{self, AliasHit, RiotClientInfo};

/// How many alias hits a fuzzy lookup inspects at most, and how many
/// current-server players it stops after.
const FUZZY_MAX_CHECK: usize = 200;
const FUZZY_MAX_RESULTS: usize = 24;
/// Concurrent LCU lookups while resolving fuzzy hits.
const LOOKUP_WORKERS: usize = 6;

/// How a search string was understood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedQuery {
    Puuid(String),
    Exact { name: String, tag: String },
    Fuzzy(String),
}

/// Standard 8-4-4-4-12 hexadecimal UUID, as used for PUUIDs.
pub fn is_puuid(text: &str) -> bool {
    let text = text.trim();
    if text.len() != 36 {
        return false;
    }
    text.split('-').enumerate().all(|(index, part)| {
        let expected = match index {
            0 => 8,
            1..=3 => 4,
            4 => 12,
            _ => return false,
        };
        part.len() == expected && part.chars().all(|c| c.is_ascii_hexdigit())
    })
}

/// Strip characters that players accidentally copy along with a name.
fn clean_input(input: &str) -> String {
    input
        .chars()
        .filter(|c| !matches!(*c, '\u{200B}'..='\u{200D}' | '\u{FEFF}' | '\u{2060}' | '\u{0000}'..='\u{001F}' | '\u{007F}'))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Classify what the user typed.
pub fn parse_query(input: &str) -> Result<ParsedQuery, String> {
    let text = clean_input(input);
    if text.is_empty() {
        return Err("请输入玩家名称、名称#标签或 PUUID".to_owned());
    }
    if is_puuid(&text) {
        return Ok(ParsedQuery::Puuid(text));
    }
    let hashes = text.matches('#').count();
    if hashes > 1 {
        return Err("格式应为 名称#标签，例如 玩家名#12345".to_owned());
    }
    if let Some((name, tag)) = text.split_once('#') {
        let name = name.trim();
        let tag = tag.trim();
        if name.is_empty() {
            return Err("请在 # 前面填写玩家名称".to_owned());
        }
        if tag.is_empty() {
            return Ok(ParsedQuery::Fuzzy(name.to_owned()));
        }
        return Ok(ParsedQuery::Exact { name: name.to_owned(), tag: tag.to_owned() });
    }
    Ok(ParsedQuery::Fuzzy(text))
}

fn is_not_found(error: &LcuError) -> bool {
    matches!(error, LcuError::Status { status, .. } if *status == 404 || *status == 400)
}

/// Confirm which alias hits exist on the current server, keeping the hit
/// order. Hits from other regions answer 404 and are skipped; a few workers
/// keep common names (hundreds of hits) fast. A single failing hit is retried
/// once and then ignored instead of aborting the whole search.
fn resolve_hits(client: &LcuClient, hits: &[AliasHit]) -> Result<Vec<Summoner>, String> {
    let started = std::time::Instant::now();
    let total = hits.len().min(FUZZY_MAX_CHECK);
    if total == 0 {
        return Ok(Vec::new());
    }
    let cursor = AtomicUsize::new(0);
    let found: Mutex<Vec<(usize, Summoner)>> = Mutex::new(Vec::new());
    let errors: Mutex<Vec<String>> = Mutex::new(Vec::new());

    std::thread::scope(|scope| {
        for _ in 0..total.min(LOOKUP_WORKERS) {
            scope.spawn(|| loop {
                let stop = found.lock().map(|guard| guard.len() >= FUZZY_MAX_RESULTS).unwrap_or(true);
                if stop {
                    break;
                }
                let index = cursor.fetch_add(1, Ordering::Relaxed);
                if index >= total {
                    break;
                }
                let puuid = &hits[index].puuid;
                let outcome = match client.summoner_by_puuid(puuid) {
                    Err(error) if !is_not_found(&error) => {
                        std::thread::sleep(std::time::Duration::from_millis(120));
                        client.summoner_by_puuid(puuid)
                    }
                    other => other,
                };
                match outcome {
                    Ok(summoner) => {
                        if let Ok(mut guard) = found.lock() {
                            if guard.len() < FUZZY_MAX_RESULTS && !guard.iter().any(|(_, seen)| seen.puuid == summoner.puuid) {
                                guard.push((index, summoner));
                            }
                        }
                    }
                    Err(error) if is_not_found(&error) => {}
                    Err(error) => {
                        let short: String = puuid.chars().take(8).collect();
                        log::warn!("[搜索] 跳过一位查询失败的候选玩家 {short}: {error}");
                        if let Ok(mut guard) = errors.lock() {
                            guard.push(format!("读取玩家资料失败：{error}"));
                        }
                    }
                }
            });
        }
    });

    let mut found = found.into_inner().unwrap_or_default();
    found.sort_by_key(|(index, _)| *index);
    let failures = errors.into_inner().unwrap_or_default();
    let results: Vec<Summoner> = found.into_iter().map(|(_, summoner)| summoner).collect();
    log::info!(
        "[搜索] 候选 {} 位，本区命中 {} 位，失败 {} 位，用时 {}ms",
        total,
        results.len(),
        failures.len(),
        started.elapsed().as_millis()
    );
    if results.is_empty() {
        if let Some(error) = failures.into_iter().last() {
            return Err(error);
        }
    }
    Ok(results)
}

/// Exact lookup through the LCU itself, used when the Riot Client lockfile is
/// unavailable. Returns None when Riot does not know the name#tag pair.
fn exact_via_lcu(client: &LcuClient, name: &str, tag: &str) -> Result<Option<Summoner>, String> {
    let puuid = match client.alias_lookup_exact(name, tag) {
        Ok(value) => value,
        Err(_) => {
            std::thread::sleep(std::time::Duration::from_millis(120));
            client.alias_lookup_exact(name, tag).map_err(|error| format!("读取玩家资料失败：{error}"))?
        }
    };
    let Some(puuid) = puuid else {
        return Ok(None);
    };
    let outcome = match client.summoner_by_puuid(&puuid) {
        Err(error) if !is_not_found(&error) => {
            std::thread::sleep(std::time::Duration::from_millis(120));
            client.summoner_by_puuid(&puuid)
        }
        other => other,
    };
    match outcome {
        Ok(summoner) => Ok(Some(summoner)),
        Err(error) if is_not_found(&error) => Ok(None),
        Err(error) => Err(format!("读取玩家资料失败：{error}")),
    }
}

/// Search for players on the current server.
pub fn search_players(client: &LcuClient, input: &str) -> Result<Vec<Summoner>, String> {
    let started = std::time::Instant::now();
    let kind = match parse_query(input) {
        Ok(ParsedQuery::Puuid(_)) => "PUUID",
        Ok(ParsedQuery::Exact { .. }) => "名称#标签",
        Ok(ParsedQuery::Fuzzy(_)) => "名称模糊",
        Err(_) => "无效输入",
    };
    log::info!("[搜索] 开始 输入={input:?} 类型={kind}");
    let result = search_players_inner(client, input);
    match &result {
        Ok(list) => log::info!(
            "[搜索] 完成 输入={input:?} 类型={kind} 命中={} 用时={}ms",
            list.len(),
            started.elapsed().as_millis()
        ),
        Err(error) => log::warn!(
            "[搜索] 失败 输入={input:?} 类型={kind} 用时={}ms 错误={error}",
            started.elapsed().as_millis()
        ),
    }
    result
}

fn search_players_inner(client: &LcuClient, input: &str) -> Result<Vec<Summoner>, String> {
    match parse_query(input)? {
        ParsedQuery::Puuid(puuid) => {
            let summoner = client
                .summoner_by_puuid(&puuid)
                .map_err(|error| match is_not_found(&error) {
                    true => "未在当前大区找到该玩家，请确认 PUUID 是否正确".to_owned(),
                    false => format!("查询玩家失败：{error}"),
                })?;
            Ok(vec![summoner])
        }
        ParsedQuery::Exact { name, tag } => {
            if let Some(info) = rc::discover() {
                match rc::alias_lookup(&info, &name, Some(&tag)) {
                    Ok(hits) => {
                        let players = resolve_hits(client, &hits)?;
                        if players.is_empty() && !hits.is_empty() {
                            return Err("未在当前大区找到该玩家：该 Riot ID 属于其他大区，或尚未在本区登录。".to_owned());
                        }
                        return Ok(players);
                    }
                    Err(error) => {
                        // A broken Riot Client connection should not block an exact
                        // lookup the LCU can answer on its own.
                        if let Some(summoner) = exact_via_lcu(client, &name, &tag)? {
                            return Ok(vec![summoner]);
                        }
                        return Err(format!("Riot ID 查询失败：{error}"));
                    }
                }
            }
            match exact_via_lcu(client, &name, &tag)? {
                Some(summoner) => Ok(vec![summoner]),
                None => Ok(Vec::new()),
            }
        }
        ParsedQuery::Fuzzy(name) => {
            let info = RiotClientInfo::discover_or_message()?;
            let hits = rc::alias_lookup(&info, &name, None)
                .map_err(|error| format!("玩家名称查询失败：{error}"))?;
            resolve_hits(client, &hits)
        }
    }
}

impl RiotClientInfo {
    /// Discovery with a user-facing Chinese error when the Riot Client is absent.
    pub fn discover_or_message() -> Result<Self, String> {
        rc::discover().ok_or_else(|| {
            "未能连接 Riot 客户端，暂时无法按名称模糊搜索。请确认游戏客户端已启动；也可以输入 名称#标签 或粘贴 PUUID 查询。"
                .to_owned()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_puuids() {
        assert!(is_puuid("f2a211a5-0d1d-5051-aeae-e635165e045a"));
        assert!(is_puuid("  F2A211A5-0D1D-5051-AEAE-E635165E045A "));
        assert!(!is_puuid("f2a211a5-0d1d-5051-aeae-e635165e045"));
        assert!(!is_puuid("玩家#1234"));
        assert!(!is_puuid("星籁歌姬"));
    }

    #[test]
    fn parses_query_forms() {
        assert_eq!(parse_query("").unwrap_err(), "请输入玩家名称、名称#标签或 PUUID");
        assert_eq!(parse_query("星籁歌姬").unwrap(), ParsedQuery::Fuzzy("星籁歌姬".into()));
        assert_eq!(
            parse_query(" 星籁歌姬 # AIR ").unwrap(),
            ParsedQuery::Exact { name: "星籁歌姬".into(), tag: "AIR".into() }
        );
        assert_eq!(parse_query("星籁歌姬#").unwrap(), ParsedQuery::Fuzzy("星籁歌姬".into()));
        assert_eq!(
            parse_query("f2a211a5-0d1d-5051-aeae-e635165e045a").unwrap(),
            ParsedQuery::Puuid("f2a211a5-0d1d-5051-aeae-e635165e045a".into())
        );
        assert!(parse_query("#1234").is_err());
        assert!(parse_query("a#b#c").is_err());
        // Zero-width characters from copy/paste are ignored.
        assert_eq!(parse_query("星籁\u{200B}歌姬").unwrap(), ParsedQuery::Fuzzy("星籁歌姬".into()));
    }
}
