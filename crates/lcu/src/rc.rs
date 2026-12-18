//! Minimal client for the local Riot Client API.
//!
//! The Riot Client (launched alongside the League Client) exposes a loopback
//! HTTPS API authenticated with the credentials in its own `lockfile`. Air
//! only uses one endpoint there: the Riot ID alias lookup that turns a player
//! name (or name#tag) into a PUUID. Everything else still comes from the LCU.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

#[derive(Debug, thiserror::Error)]
pub enum RiotClientError {
    #[error("HTTP 请求失败: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Riot Client 返回 {status}: {body}")]
    Status { status: u16, body: String },
    #[error("无法解析 Riot Client 响应: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Riot Client 未运行或无法读取 lockfile")]
    NotRunning,
}

/// Loopback address + Basic-auth password of the Riot Client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiotClientInfo {
    pub port: u16,
    pub token: String,
}

/// One alias lookup result: a Riot ID and its PUUID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasHit {
    pub puuid: String,
    pub game_name: String,
    pub tag_line: String,
}

/// Parse the five colon-separated lockfile fields: `name:pid:port:password:protocol`.
pub fn parse_lockfile(text: &str) -> Option<RiotClientInfo> {
    let mut parts = text.trim().split(':');
    let _name = parts.next()?;
    let _pid = parts.next()?;
    let port = parts.next()?.trim().parse::<u16>().ok()?;
    let token = parts.next()?.trim();
    if port == 0 || token.is_empty() {
        return None;
    }
    Some(RiotClientInfo { port, token: token.to_owned() })
}

fn lockfile_candidates() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Ok(custom) = std::env::var("AIR_RC_LOCKFILE") {
        paths.push(PathBuf::from(custom.trim()));
    }
    #[cfg(windows)]
    {
        // Tencent / WeGame installs keep the Riot Client data beside the game.
        for root in ["C:", "D:", "E:"] {
            paths.push(PathBuf::from(format!(
                r"{root}\WeGameApps\英雄联盟\Riot Client Data\User Data\Config\lockfile"
            )));
        }
        // Global installs.
        paths.push(PathBuf::from(r"C:\Program Files\Riot Games\Riot Client\Config\lockfile"));
        paths.push(PathBuf::from(r"C:\Riot Games\Riot Client\Config\lockfile"));
        // Derive from a running RiotClientServices.exe (covers custom install dirs).
        if let Some(exe) = riot_client_exe() {
            if let Some(dir) = exe.parent() {
                paths.push(dir.join("Config").join("lockfile"));
                if let Some(root) = dir.parent() {
                    paths.push(root.join("Riot Client Data").join("User Data").join("Config").join("lockfile"));
                    paths.push(root.join("Riot Client Data").join("Config").join("lockfile"));
                }
            }
        }
    }
    paths
}

/// Locate a running RiotClientServices.exe and return its full path.
#[cfg(windows)]
fn riot_client_exe() -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    fn utf16_name(buffer: &[u16]) -> String {
        let len = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..len])
    }

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        let mut next = Process32FirstW(snapshot, &mut entry) != 0;
        while next {
            if utf16_name(&entry.szExeFile).eq_ignore_ascii_case("RiotClientServices.exe") {
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                if !handle.is_null() {
                    let mut buffer = [0_u16; 1024];
                    let mut len = buffer.len() as u32;
                    if QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len) != 0 {
                        found = Some(PathBuf::from(OsString::from_wide(&buffer[..len as usize])));
                    }
                    CloseHandle(handle);
                }
                if found.is_some() {
                    break;
                }
            }
            next = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        found
    }
}

/// Read the first usable Riot Client lockfile, or None when it is not running.
pub fn discover() -> Option<RiotClientInfo> {
    if let (Ok(port), Ok(token)) = (std::env::var("AIR_RC_PORT"), std::env::var("AIR_RC_TOKEN")) {
        if let Ok(port) = port.trim().parse::<u16>() {
            if port > 0 && !token.trim().is_empty() {
                return Some(RiotClientInfo { port, token: token.trim().to_owned() });
            }
        }
    }
    for path in lockfile_candidates() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Some(info) = parse_lockfile(&text) {
                return Some(info);
            }
        }
    }
    None
}

/// Percent-encode a query value (UTF-8); spaces become %20.
pub fn encode_query(value: &str) -> String {
    let mut out = String::with_capacity(value.len() * 2);
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*byte as char),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[derive(Debug, Deserialize, Default)]
struct RawAliasEnvelope {
    #[serde(default)]
    alias: RawAlias,
    #[serde(default)]
    puuid: String,
}

#[derive(Debug, Deserialize, Default)]
struct RawAlias {
    #[serde(default)]
    game_name: String,
    #[serde(default)]
    tag_line: String,
}

/// Parse the JSON array returned by /player-account/aliases/v1/lookup.
pub fn parse_alias_lookup(body: &str) -> Result<Vec<AliasHit>, serde_json::Error> {
    let raw: Vec<RawAliasEnvelope> = serde_json::from_str(body)?;
    Ok(raw
        .into_iter()
        .filter(|entry| !entry.puuid.trim().is_empty())
        .map(|entry| AliasHit {
            puuid: entry.puuid,
            game_name: entry.alias.game_name,
            tag_line: entry.alias.tag_line,
        })
        .collect())
}

/// Look up Riot IDs by name (fuzzy) or by name + tag line (exact).
pub fn alias_lookup(
    info: &RiotClientInfo,
    game_name: &str,
    tag_line: Option<&str>,
) -> Result<Vec<AliasHit>, RiotClientError> {
    let http = reqwest::blocking::Client::builder()
        .danger_accept_invalid_certs(true)
        .no_proxy()
        .connect_timeout(Duration::from_millis(1_200))
        .timeout(Duration::from_millis(2_500))
        .build()?;
    let mut path = format!(
        "/player-account/aliases/v1/lookup?gameName={}",
        encode_query(game_name.trim())
    );
    if let Some(tag) = tag_line.map(str::trim).filter(|tag| !tag.is_empty()) {
        path.push_str("&tagLine=");
        path.push_str(&encode_query(tag));
    }
    let url = format!("https://127.0.0.1:{}{}", info.port, path);
    let response = http
        .get(&url)
        .basic_auth("riot", Some(&info.token))
        .header(reqwest::header::ACCEPT, "application/json")
        .send()?;
    let status = response.status();
    let body = response.text()?;
    if !status.is_success() {
        return Err(RiotClientError::Status {
            status: status.as_u16(),
            body: body.chars().take(160).collect(),
        });
    }
    Ok(parse_alias_lookup(&body)?)
}

#[derive(Debug, Deserialize, Default)]
struct RawNamesetEnvelope {
    #[serde(default)]
    namesets: Vec<RawNameset>,
}

#[derive(Debug, Deserialize, Default)]
struct RawNameset {
    #[serde(default)]
    puuid: String,
    #[serde(default)]
    gnt: RawGnt,
}

#[derive(Debug, Deserialize, Default)]
struct RawGnt {
    #[serde(default, alias = "gameName")]
    game_name: String,
    #[serde(default, alias = "tagLine")]
    tag_line: String,
}

/// Parse the JSON object returned by /player-account/lookup/v1/namesets-for-puuids.
pub fn parse_namesets(body: &str) -> Result<Vec<AliasHit>, serde_json::Error> {
    let raw: RawNamesetEnvelope = serde_json::from_str(body)?;
    Ok(raw
        .namesets
        .into_iter()
        .filter(|entry| !entry.puuid.trim().is_empty())
        .map(|entry| AliasHit {
            puuid: entry.puuid.trim().to_owned(),
            game_name: entry.gnt.game_name.trim().to_owned(),
            tag_line: entry.gnt.tag_line.trim().to_owned(),
        })
        .collect())
}

/// Resolve Riot IDs for a batch of PUUIDs through the Riot Client.
pub fn nameset_lookup(
    info: &RiotClientInfo,
    puuids: &[String],
) -> Result<Vec<AliasHit>, RiotClientError> {
    if puuids.is_empty() {
        return Ok(Vec::new());
    }
    let http = reqwest::blocking::Client::builder()
        .danger_accept_invalid_certs(true)
        .no_proxy()
        .connect_timeout(Duration::from_millis(1_200))
        .timeout(Duration::from_millis(2_500))
        .build()?;
    let url = format!(
        "https://127.0.0.1:{}/player-account/lookup/v1/namesets-for-puuids",
        info.port
    );
    let payload = serde_json::json!({ "puuids": puuids });
    let response = http
        .post(&url)
        .basic_auth("riot", Some(&info.token))
        .header(reqwest::header::ACCEPT, "application/json")
        .json(&payload)
        .send()?;
    let status = response.status();
    let body = response.text()?;
    if !status.is_success() {
        return Err(RiotClientError::Status {
            status: status.as_u16(),
            body: body.chars().take(160).collect(),
        });
    }
    Ok(parse_namesets(&body)?)
}

/// Is a Riot Client lockfile readable at the given path? Kept for tests/tools.
pub fn read_lockfile(path: &Path) -> Option<RiotClientInfo> {
    parse_lockfile(&std::fs::read_to_string(path).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_riot_client_lockfile() {
        let info = parse_lockfile("Riot Client:1234:55284:secret-pass:https").unwrap();
        assert_eq!(info.port, 55284);
        assert_eq!(info.token, "secret-pass");
        assert!(parse_lockfile("").is_none());
        assert!(parse_lockfile("Riot Client:1:0:tok:https").is_none());
    }

    #[test]
    fn encodes_query_values() {
        assert_eq!(encode_query("Mini"), "Mini");
        assert_eq!(encode_query("快让我"), "%E5%BF%AB%E8%AE%A9%E6%88%91");
        assert_eq!(encode_query("A B#1"), "A%20B%231");
    }

    #[test]
    fn parses_nameset_lookup_response() {
        let body = r#"{"namesets":[{"puuid":"p-1","gnt":{"gameName":"快让我","tagLine":"65731"}},{"puuid":"p-2","gnt":{"game_name":"Mini","tag_line":"1"}}]}"#;
        let hits = parse_namesets(body).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].puuid, "p-1");
        assert_eq!(hits[0].game_name, "快让我");
        assert_eq!(hits[0].tag_line, "65731");
        assert_eq!(hits[1].game_name, "Mini");
    }

    #[test]
    fn parses_alias_lookup_response() {
        let body = r#"[{"alias":{"game_name":"快让我","tag_line":"65731"},"puuid":"p-1"},
                       {"alias":{"game_name":"Mini","tag_line":"36847"},"puuid":"p-2"},
                       {"alias":{"game_name":"broken","tag_line":"0"},"puuid":""}]"#;
        let hits = parse_alias_lookup(body).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].game_name, "快让我");
        assert_eq!(hits[0].tag_line, "65731");
        assert_eq!(hits[0].puuid, "p-1");
        assert!(parse_alias_lookup("[]").unwrap().is_empty());
        assert!(parse_alias_lookup("{}").is_err());
    }
}
