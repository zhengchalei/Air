//! Tiny JSON settings file at `%APPDATA%\Air\settings.json`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Bumped whenever stored defaults change in a way that should reach existing installs.
/// 1: the default theme moved from Starlight to the LeagueAkari-style Light theme.
pub const CURRENT_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct RecentPlayer {
    #[serde(default)]
    pub puuid: String,
    /// `名称 #标签` as last shown.
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub icon_id: i64,
    /// SGP shard id when known (empty = current shard).
    #[serde(default)]
    pub server: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    /// Schema version; 0 / missing means "written before themed defaults existed".
    #[serde(default)]
    pub version: u32,
    /// Theme key ("light", "starlight", "hextech").
    #[serde(default)]
    pub theme: Option<String>,
    /// Automatically accept a ready check (auto-accept).
    #[serde(default)]
    pub auto_accept: bool,
    /// High frame-rate mode: disable idle frame throttles and repaint continuously
    /// while the main window is active.
    #[serde(default)]
    pub high_frame_rate: bool,
    /// Closing the window hides Air to the notification area instead of quitting.
    #[serde(default = "default_true")]
    pub tray_on_close: bool,
    /// Show the side mini window docked to the right of the League client during
    /// lobby / matchmaking / ready check / champion select.
    #[serde(default = "default_true")]
    pub mini_window: bool,
    /// Recently queried players, newest first.
    #[serde(default)]
    pub recent_players: Vec<RecentPlayer>,
    /// Bookmarked / starred players pinned on the query page.
    #[serde(default)]
    pub bookmarked_players: Vec<RecentPlayer>,
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            theme: None,
            auto_accept: false,
            high_frame_rate: false,
            tray_on_close: true,
            mini_window: true,
            recent_players: Vec::new(),
            bookmarked_players: Vec::new(),
        }
    }
}

impl Settings {
    /// Bring an older settings file forward. Before version 1, selecting no theme
    /// still saved "starlight" automatically; drop it so the new light default shows.
    pub fn migrate(&mut self) {
        if self.version < CURRENT_VERSION {
            self.theme = None;
            self.version = CURRENT_VERSION;
        }
    }

    /// Record a queried player at the front of the history (max 10 entries).
    pub fn remember_player(&mut self, entry: RecentPlayer) {
        if entry.puuid.trim().is_empty() {
            return;
        }
        self.recent_players.retain(|item| item.puuid != entry.puuid);
        self.recent_players.insert(0, entry);
        self.recent_players.truncate(8);
    }

    pub fn remove_recent_player(&mut self, puuid: &str) {
        self.recent_players.retain(|item| item.puuid != puuid);
    }

    pub fn clear_recent_players(&mut self) {
        self.recent_players.clear();
    }

    pub fn is_bookmarked(&self, puuid: &str) -> bool {
        !puuid.trim().is_empty() && self.bookmarked_players.iter().any(|item| item.puuid == puuid)
    }

    /// Toggle bookmark status for a player; returns true when now bookmarked.
    pub fn toggle_bookmark(&mut self, entry: RecentPlayer) -> bool {
        if entry.puuid.trim().is_empty() {
            return false;
        }
        if let Some(pos) = self.bookmarked_players.iter().position(|item| item.puuid == entry.puuid) {
            self.bookmarked_players.remove(pos);
            false
        } else {
            self.bookmarked_players.insert(0, entry);
            self.bookmarked_players.truncate(20);
            true
        }
    }
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("Air").join("settings.json"))
}

fn legacy_settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("Aria").join("settings.json"))
}

pub fn load() -> Settings {
    let Some(path) = settings_path() else {
        return Settings::default();
    };
    let (text, from_legacy) = match std::fs::read_to_string(&path) {
        Ok(text) => (Some(text), false),
        Err(_) => (
            legacy_settings_path().and_then(|legacy| std::fs::read_to_string(legacy).ok()),
            true,
        ),
    };
    let Some(text) = text else {
        return Settings::default();
    };
    let mut settings: Settings = serde_json::from_str(&text).unwrap_or_default();
    let before = settings.clone();
    settings.migrate();
    if settings != before || from_legacy {
        save(&settings);
    }
    settings
}

pub fn save(settings: &Settings) {
    let Some(path) = settings_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_theme_is_reset_to_new_default() {
        let mut legacy = Settings {
            version: 0,
            theme: Some("starlight".into()),
            auto_accept: false,
            high_frame_rate: false,
            tray_on_close: true,
            mini_window: true,
            recent_players: Vec::new(),
            bookmarked_players: Vec::new(),
        };
        legacy.migrate();
        assert_eq!(legacy.version, CURRENT_VERSION);
        assert!(legacy.theme.is_none());
        // A theme chosen after the migration survives later loads.
        legacy.theme = Some("hextech".into());
        legacy.migrate();
        assert_eq!(legacy.theme.as_deref(), Some("hextech"));
    }

    #[test]
    fn auto_accept_survives_serialization_round_trip() {
        let mut settings = Settings::default();
        assert!(!settings.auto_accept);
        settings.auto_accept = true;
        let json = serde_json::to_string(&settings).unwrap();
        let mut parsed: Settings = serde_json::from_str(&json).unwrap();
        assert!(parsed.auto_accept);
        // Migration never resets the user's auto-accept choice.
        parsed.migrate();
        assert!(parsed.auto_accept);
        // Older files without the field keep auto-accept off.
        let legacy: Settings = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert!(!legacy.auto_accept);
    }

    #[test]
    fn missing_version_deserialises_as_legacy() {
        let parsed: Settings = serde_json::from_str(r#"{"theme":"starlight","auto_accept":false,"tray_on_close":true}"#).unwrap();
        assert_eq!(parsed.version, 0);
        assert!(parsed.recent_players.is_empty());
        // Older files without the field keep the mini window enabled by default.
        assert!(parsed.mini_window);
        let off: Settings = serde_json::from_str(r#"{"version":1,"mini_window":false}"#).unwrap();
        assert!(!off.mini_window);
    }

    #[test]
    fn remember_player_moves_to_front_and_caps() {
        let mut settings = Settings::default();
        settings.remember_player(RecentPlayer { puuid: "a".into(), label: "A".into(), icon_id: 1, server: String::new() });
        settings.remember_player(RecentPlayer { puuid: "b".into(), label: "B".into(), icon_id: 2, server: String::new() });
        settings.remember_player(RecentPlayer { puuid: "a".into(), label: "A2".into(), icon_id: 3, server: String::new() });
        assert_eq!(settings.recent_players.len(), 2);
        assert_eq!(settings.recent_players[0].puuid, "a");
        assert_eq!(settings.recent_players[0].label, "A2");
        for i in 0..10 {
            settings.remember_player(RecentPlayer { puuid: format!("p{i}"), label: format!("P{i}"), icon_id: 0, server: String::new() });
        }
        assert_eq!(settings.recent_players.len(), 8);
        assert_eq!(settings.recent_players[0].puuid, "p9");
        // Empty PUUID entries are ignored.
        settings.remember_player(RecentPlayer { puuid: "".into(), label: "x".into(), icon_id: 0, server: String::new() });
        assert_eq!(settings.recent_players.len(), 8);

        settings.remove_recent_player("p9");
        assert_eq!(settings.recent_players.len(), 7);
        settings.clear_recent_players();
        assert!(settings.recent_players.is_empty());

        assert!(settings.toggle_bookmark(RecentPlayer { puuid: "star-1".into(), label: "Faker #KR1".into(), icon_id: 7, server: String::new() }));
        assert!(settings.is_bookmarked("star-1"));
        assert!(!settings.toggle_bookmark(RecentPlayer { puuid: "star-1".into(), label: "Faker #KR1".into(), icon_id: 7, server: String::new() }));
        assert!(!settings.is_bookmarked("star-1"));
    }
}
