//! Air's League Client (LCU) layer.
//!
//! This crate knows nothing about GPUI or windows: it discovers a running
//! League Client, speaks to its local HTTPS API and WebSocket, maps the JSON
//! into small domain types, caches icons, and falls back to demo data when the
//! client is not running.

pub mod assets;
pub mod balance;
pub mod catalogs;
pub mod client;
pub mod discovery;
pub mod mock;
pub mod models;
pub mod rc;
pub mod search;
pub mod service;
pub mod sgp;
pub mod timeline;
pub mod ws;

pub use balance::{AugmentMeta, BalanceMode, BalanceValue, ChampionBalance};
pub use client::{LcuClient, LcuError, custom_lobby_body};
pub use discovery::{ClientInfo, DiscoverFailure, DiscoverySource};
pub use models::{
    AugmentInfo, BenchChampion, ChampSelectInfo, ChampSelectLive, ChampSelectSlot, ChampionChoice, ClaimOption, ClaimOutcome,
    ClaimOverview, ClaimableReward, HonorBallot, HonorCandidate, HonorVotePool, ItemInfo, LiveGameInfo, LivePlayer,
    MatchDetail, MatchPlayer, MatchSummary, MatchTeam,
    PlayerRank, RankedEntry, ReadyCheckInfo, ReplayMetadata, SkinOption, SpellInfo, Summoner, Teammate,
    is_apex_tier, parse_match_detail, parse_matches, parse_ranked_stats, phase_label, queue_label, tier_label,
    unranked_queue_entries,
};
pub use search::{ParsedQuery, parse_query, search_players};
pub use service::{Origin, ServiceCmd, Snapshot, spawn_service};
pub use timeline::{
    JungleProfile, MatchTimeline, ParticipantFrame, TimelineEntry, TimelineEvent, TimelineFrame, TimelinePosition,
    TimelineSummary, format_game_time, parse_timeline, summarize,
};
