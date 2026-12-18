//! Side mini window docked to the right edge of the League client window.
//!
//! It is a second, frameless GPUI window without a taskbar button. A Win32
//! dock thread keeps it flush against the League client's right edge (left
//! when there is no room), follows the client's size, and hides it when the
//! client is minimized or the phase has nothing to offer.
//!
//! Content by phase:
//! * ChampSelect - current champion, bench champions (one click to swap),
//!   reroll / reroll-and-grab-back, and the unlocked skins of the current
//!   champion as a one-click tile grid (no dropdown).
//! * ReadyCheck  - accept / decline with the current response state.
//! * Lobby / Matchmaking - phase hint.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use air_lcu::assets;
use air_lcu::{
    BalanceMode, ChampionBalance, ChampSelectLive, ChampionChoice, LcuClient, ReadyCheckInfo, ServiceCmd, SkinOption, Snapshot,
};
use air_ui::components as ui;
use air_ui::icons::{self, Icon};
use air_ui::theme::{FONT_UI, Theme, ThemeId, with_alpha};
use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, Div, FontWeight, Render, Task, TitlebarOptions, Window, WindowBounds,
    WindowControlArea, WindowDecorations, WindowHandle, WindowOptions, Stateful as GpuiStateful, div, img,
    point, px, size, white,
};

/// Window title; `winutil` matches the main window by the exact title "Air".
pub const MINI_TITLE: &str = "Air 对局小窗";

/// Open the side mini window (created hidden; the dock thread shows it when a
/// live client enters a supported phase).
pub fn open(
    cx: &mut App,
    quitting: Rc<Cell<bool>>,
    cmd_tx: flume::Sender<ServiceCmd>,
    auto_tx: flume::Sender<bool>,
    initial_theme: ThemeId,
    high_frame_rate: bool,
) -> Option<WindowHandle<MiniView>> {
    let bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(340.), px(600.)) };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(300.), px(360.))),
        titlebar: Some(TitlebarOptions {
            title: Some(MINI_TITLE.into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_decorations: Some(WindowDecorations::Client),
        app_id: Some("air-mini".into()),
        focus: false,
        show: false,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: if high_frame_rate { None } else { Some(Duration::from_micros(33_333)) },
        low_power_frame_interval: if high_frame_rate { None } else { Some(Duration::from_micros(33_333)) },
        thermal_frame_interval: if high_frame_rate { None } else { Some(Duration::from_micros(16_667)) },
        ..Default::default()
    };
    let result = cx.open_window(options, move |window, cx| {
        if let Ok(handle) = raw_window_handle::HasWindowHandle::window_handle(window) {
            if let raw_window_handle::RawWindowHandle::Win32(win32) = handle.as_raw() {
                crate::winutil::register_mini_window(win32.hwnd.get() as *mut std::ffi::c_void);
            }
        }
        cx.new(|cx| MiniView::new(cx, ThemeId::palette(initial_theme), quitting, cmd_tx, auto_tx))
    });
    match result {
        Ok(handle) => Some(handle),
        Err(error) => {
            log::warn!("无法创建对局小窗: {error}");
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MiniAction {
    PickChampion(i64, i64),
    BenchSwap(i64),
    Reroll,
    RerollGrabBack(i64),
    SelectSkin(i64),
    AcceptReady,
    DeclineReady,
}

impl MiniAction {
    fn busy_label(self) -> &'static str {
        match self {
            Self::PickChampion(..) => "正在选择英雄…",
            Self::BenchSwap(_) => "正在切换英雄…",
            Self::Reroll | Self::RerollGrabBack(_) => "正在重随…",
            Self::SelectSkin(_) => "正在切换皮肤…",
            Self::AcceptReady => "正在接受对局…",
            Self::DeclineReady => "正在拒绝对局…",
        }
    }

    fn done_label(self) -> &'static str {
        match self {
            Self::PickChampion(..) => "已选择英雄",
            Self::BenchSwap(_) => "已切换英雄",
            Self::Reroll => "已重随",
            Self::RerollGrabBack(_) => "已重随并取回原英雄",
            Self::SelectSkin(_) => "已切换皮肤",
            Self::AcceptReady => "已接受对局",
            Self::DeclineReady => "已拒绝对局",
        }
    }

    fn fail_label(self) -> &'static str {
        match self {
            Self::PickChampion(..) => "选择英雄",
            Self::BenchSwap(_) => "切换英雄",
            Self::Reroll | Self::RerollGrabBack(_) => "重随",
            Self::SelectSkin(_) => "切换皮肤",
            Self::AcceptReady => "接受对局",
            Self::DeclineReady => "拒绝对局",
        }
    }
}

enum ActionMsg {
    Done { action: MiniAction, result: Result<(), String> },
    Repaint,
    Dismiss,
    BalanceLoaded {
        mode: BalanceMode,
        values: HashMap<u32, ChampionBalance>,
        names: HashMap<u32, String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SkinFilter {
    #[default]
    All,
    Skins,
    Chromas,
}

pub struct MiniView {
    theme_id: ThemeId,
    theme: Theme,
    snapshot: Option<Snapshot>,
    enabled: bool,
    /// Mirrors the saved auto-accept setting; toggled from the ready-check panel.
    auto_accept: bool,
    /// Reports auto-accept toggles back to the main window (which saves them).
    auto_tx: flume::Sender<bool>,
    /// Phase the user hid the mini window in; cleared when the phase changes.
    dismissed_phase: Option<String>,
    quit_flag: Rc<Cell<bool>>,
    close_hook_installed: bool,
    cmd_tx: flume::Sender<ServiceCmd>,
    action_tx: flume::Sender<ActionMsg>,
    busy: Option<&'static str>,
    feedback: Option<(String, bool)>,
    /// Champion + skin ids whose preview tiles were already requested.
    skin_fetch_key: Option<String>,
    /// Active filter for skin / chroma tiles.
    skin_filter: SkinFilter,
    /// Mode balance data (ARAM / 海克斯大乱斗) for the champions on screen.
    balances: HashMap<u32, ChampionBalance>,
    balance_names: HashMap<u32, String>,
    balance_loaded_mode: Option<BalanceMode>,
    balance_key: Option<String>,
    balance_loading: bool,
    _action_task: Task<()>,
}

impl MiniView {
    fn new(
        cx: &mut Context<Self>,
        theme: Theme,
        quitting: Rc<Cell<bool>>,
        cmd_tx: flume::Sender<ServiceCmd>,
        auto_tx: flume::Sender<bool>,
    ) -> Self {
        let (action_tx, action_rx) = flume::unbounded::<ActionMsg>();
        let action_task = cx.spawn(async move |this, cx| {
            while let Ok(msg) = action_rx.recv_async().await {
                let result = this.update(cx, |view, cx| match msg {
                    ActionMsg::Done { action, result } => view.finish_action(action, result, cx),
                    ActionMsg::Repaint => {
                        view.update_wanted();
                        cx.notify();
                    }
                    ActionMsg::Dismiss => view.dismiss(cx),
                    ActionMsg::BalanceLoaded { mode, values, names } => {
                        view.apply_balance_loaded(mode, values, names, cx);
                    }
                });
                if result.is_err() {
                    break;
                }
            }
        });
        Self {
            theme_id: theme.id,
            theme,
            snapshot: None,
            enabled: true,
            auto_accept: false,
            auto_tx,
            dismissed_phase: None,
            quit_flag: quitting,
            close_hook_installed: false,
            cmd_tx,
            action_tx,
            busy: None,
            feedback: None,
            skin_fetch_key: None,
            skin_filter: SkinFilter::All,
            balances: HashMap::new(),
            balance_names: HashMap::new(),
            balance_loaded_mode: None,
            balance_key: None,
            balance_loading: false,
            _action_task: action_task,
        }
    }

    /// Push the newest snapshot, settings and theme from the main window.
    pub fn sync(
        &mut self,
        snapshot: Option<Snapshot>,
        enabled: bool,
        auto_accept: bool,
        theme_id: ThemeId,
        cx: &mut Context<Self>,
    ) {
        let prev_phase = self.snapshot.as_ref().map(|s| s.phase.clone());
        let next_phase = snapshot.as_ref().map(|s| s.phase.clone());
        let prev_champ = self.snapshot.as_ref().and_then(|s| s.champ_live.as_ref()).map(|l| l.current_champion_id);
        let next_champ = snapshot.as_ref().and_then(|s| s.champ_live.as_ref()).map(|l| l.current_champion_id);
        if prev_champ != next_champ {
            self.skin_filter = SkinFilter::All;
        }
        if prev_phase != next_phase {
            self.dismissed_phase = None;
            self.feedback = None;
        }
        if self.theme_id != theme_id {
            self.theme_id = theme_id;
            self.theme = ThemeId::palette(theme_id);
        }
        self.enabled = enabled;
        self.auto_accept = auto_accept;
        self.snapshot = snapshot;
        self.update_wanted();
        self.ensure_skin_tiles();
        self.ensure_balance_data();
        cx.notify();
    }

    /// Whether the mini window should currently be visible.
    fn wanted_now(&self) -> bool {
        if !self.enabled {
            return false;
        }
        let Some(snapshot) = &self.snapshot else {
            return false;
        };
        if !snapshot.connected() {
            return false;
        }
        let phase = snapshot.phase.as_str();
        if !matches!(phase, "Lobby" | "Matchmaking" | "ReadyCheck" | "ChampSelect") {
            return false;
        }
        if phase == "ChampSelect" && snapshot.champ_live.as_ref().is_some_and(|live| live.is_spectating) {
            return false;
        }
        self.dismissed_phase.as_deref() != Some(phase)
    }

    fn update_wanted(&self) {
        crate::winutil::set_mini_wanted(self.wanted_now());
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        if let Some(snapshot) = &self.snapshot {
            self.dismissed_phase = Some(snapshot.phase.clone());
        }
        self.update_wanted();
        cx.notify();
    }

    /// Download preview tiles for the current champion's skins when they are
    /// not cached yet (a fresh champion / skin list triggers one request).
    fn ensure_skin_tiles(&mut self) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        if !snapshot.connected() {
            return;
        }
        let Some(info) = snapshot.info.clone() else {
            return;
        };
        let Some(live) = &snapshot.champ_live else {
            return;
        };
        // Current champion, bench champions and teammates all need their real
        // square icons; skins / chromas need their preview tiles.
        let mut champion_ids: Vec<i64> = Vec::new();
        let mut push_champion = |id: i64| {
            if id > 0 && !champion_ids.contains(&id) {
                champion_ids.push(id);
            }
        };
        push_champion(live.current_champion_id);
        for bench in &live.bench {
            push_champion(bench.champion_id);
        }
        for slot in &live.my_team {
            push_champion(slot.champion_id);
        }
        for choice in &live.subset_champions {
            push_champion(choice.champion_id);
        }
        let missing_champions: Vec<u32> = champion_ids
            .iter()
            .map(|id| id.unsigned_abs() as u32)
            .filter(|id| assets::existing_champion_icon(*id).is_none())
            .collect();
        let jobs: Vec<(i64, String)> = live
            .skins
            .iter()
            .filter(|skin| assets::existing_skin_tile(skin.id).is_none() && !skin.preview_path.is_empty())
            .map(|skin| (skin.id, skin.preview_path.clone()))
            .collect();
        let key = format!(
            "{}|{}",
            champion_ids.iter().map(i64::to_string).collect::<Vec<_>>().join(","),
            live.skins.iter().map(|skin| skin.id.to_string()).collect::<Vec<_>>().join(",")
        );
        if self.skin_fetch_key.as_deref() == Some(key.as_str()) || (jobs.is_empty() && missing_champions.is_empty()) {
            self.skin_fetch_key = Some(key);
            return;
        }
        self.skin_fetch_key = Some(key);
        let tx = self.action_tx.clone();
        std::thread::Builder::new()
            .name("air-mini-assets".to_owned())
            .spawn(move || {
                if let Ok(client) = LcuClient::new(info) {
                    for id in missing_champions {
                        assets::ensure_champion_icon(id, Some(&client));
                    }
                    for (id, path) in jobs {
                        assets::ensure_skin_tile(id, &path, &client);
                    }
                }
                let _ = tx.send(ActionMsg::Repaint);
            })
            .ok();
    }

    /// Which ARAM-style balance table applies to the current champion select.
    fn balance_mode(&self) -> Option<BalanceMode> {
        let snapshot = self.snapshot.as_ref()?;
        let game = snapshot.live_game.as_ref()?;
        let queue = game.queue.trim();
        if queue.contains("海克斯") {
            Some(BalanceMode::HexAram)
        } else if queue.contains("极地") || queue.contains("大乱斗") {
            Some(BalanceMode::Aram)
        } else if game.game_mode.eq_ignore_ascii_case("KIWI") {
            Some(BalanceMode::HexAram)
        } else {
            None
        }
    }

    /// Start a background load whenever the set of champions shown in the
    /// champion-select panels changes. Results arrive via `ActionMsg::BalanceLoaded`.
    fn ensure_balance_data(&mut self) {
        let in_champ_select = self
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.connected() && snapshot.phase == "ChampSelect");
        if !in_champ_select {
            if self.balance_loaded_mode.is_some() || !self.balances.is_empty() || self.balance_loading {
                self.balances.clear();
                self.balance_names.clear();
                self.balance_loaded_mode = None;
                self.balance_key = None;
                self.balance_loading = false;
            }
            return;
        }
        let Some(mode) = self.balance_mode() else {
            return;
        };
        if self.balance_loaded_mode != Some(mode) {
            self.balances.clear();
            self.balance_loaded_mode = Some(mode);
            self.balance_key = None;
        }
        let Some(mut ids) = self.snapshot.as_ref().and_then(|snapshot| snapshot.champ_live.as_ref()).map(|live| {
            let mut ids: Vec<u32> = Vec::new();
            let mut push = |id: i64| {
                let id = id.unsigned_abs() as u32;
                if id > 0 && !ids.contains(&id) {
                    ids.push(id);
                }
            };
            push(live.current_champion_id);
            for bench in &live.bench {
                push(bench.champion_id);
            }
            for choice in &live.subset_champions {
                push(choice.champion_id);
            }
            ids
        }) else {
            return;
        };
        if ids.is_empty() {
            return;
        }
        ids.sort_unstable();
        let key = format!(
            "{}|{}",
            mode.key(),
            ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
        );
        if self.balance_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.balance_key = Some(key);
        let missing: Vec<u32> = ids.into_iter().filter(|id| !self.balances.contains_key(id)).collect();
        if missing.is_empty() {
            self.balance_loading = false;
            return;
        }
        self.balance_loading = true;
        let info = self.snapshot.as_ref().and_then(|snapshot| snapshot.info.clone());
        let tx = self.action_tx.clone();
        std::thread::Builder::new()
            .name("air-mini-balance".to_owned())
            .spawn(move || {
                let client = info.and_then(|info| LcuClient::new(info).ok());
                let names: HashMap<u32, String> = client
                    .as_ref()
                    .map(|client| client.champion_names().as_ref().clone())
                    .unwrap_or_default();
                let aliases: HashMap<u32, String> = if mode == BalanceMode::Aram {
                    client.as_ref().map(LcuClient::champion_aliases).unwrap_or_default()
                } else {
                    HashMap::new()
                };
                let mut values = HashMap::new();
                for id in missing {
                    let balance = match mode {
                        BalanceMode::HexAram => air_lcu::balance::hex_champion_balance(id),
                        BalanceMode::Aram => {
                            let alias = aliases.get(&id).map(String::as_str).unwrap_or("");
                            air_lcu::balance::aram_champion_balance(alias)
                        }
                    };
                    values.insert(id, balance);
                }
                let _ = tx.send(ActionMsg::BalanceLoaded { mode, values, names });
            })
            .ok();
    }

    fn apply_balance_loaded(
        &mut self,
        mode: BalanceMode,
        values: HashMap<u32, ChampionBalance>,
        names: HashMap<u32, String>,
        cx: &mut Context<Self>,
    ) {
        if !names.is_empty() {
            self.balance_names.extend(names);
        }
        if self.balance_mode() == Some(mode) {
            self.balances.extend(values);
            self.balance_loading = false;
        }
        cx.notify();
    }

    /// Colored tier / win-rate pill (T0–T1 strong, T3–T5 weak) for 海克斯大乱斗.
    fn balance_badge(&self, balance: &ChampionBalance, compact: bool) -> Option<Div> {
        let theme = self.theme;
        let (text, color) = if !balance.tier.trim().is_empty() {
            let color = match balance.tier.trim() {
                "T0" | "T1" => theme.success,
                "T2" => theme.accent,
                _ => theme.danger,
            };
            let text = if compact {
                balance.tier.trim().to_owned()
            } else if let Some(win_rate) = balance.win_rate {
                format!("{} · {:.1}%", balance.tier.trim(), win_rate)
            } else {
                balance.tier.trim().to_owned()
            };
            (text, color)
        } else if let Some(win_rate) = balance.win_rate {
            (format!("{win_rate:.1}%"), theme.text_muted)
        } else {
            return None;
        };
        Some(
            div()
                .flex_none()
                .h(px(16.))
                .px(px(5.))
                .rounded(px(5.))
                .border_1()
                .border_color(with_alpha(color, 0.4))
                .bg(with_alpha(color, if theme.dark { 0.2 } else { 0.12 }))
                .flex()
                .items_center()
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(with_alpha(color, 1.0))
                .whitespace_nowrap()
                .child(text),
        )
    }

    fn balance_chips(&self, balance: &ChampionBalance, compact: bool) -> Div {
        let theme = self.theme;
        let mut row = div().flex().flex_row().items_center().gap(px(3.)).flex_wrap();
        for value in &balance.adjustments {
            let color = if value.is_buff() {
                theme.success
            } else if value.is_nerf() {
                theme.danger
            } else {
                theme.text_subtle
            };
            let text = if compact {
                format!("{}{}", balance_short_label(&value.label), value.display)
            } else {
                format!("{} {}", value.label, value.display)
            };
            row = row.child(
                div()
                    .flex_none()
                    .h(px(16.))
                    .px(px(4.))
                    .rounded(px(5.))
                    .bg(with_alpha(color, if theme.dark { 0.18 } else { 0.10 }))
                    .flex()
                    .items_center()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(with_alpha(color, 1.0))
                    .whitespace_nowrap()
                    .child(text),
            );
        }
        row
    }

    fn balance_status_text(&self, text: &str) -> Div {
        let theme = self.theme;
        div()
            .whitespace_nowrap()
            .text_size(px(12.))
            .text_color(theme.text_subtle())
            .child(text.to_owned())
    }

    /// Balance badge + adjustment chips (or a loading / unavailable hint).
    /// With `compact` the badge is omitted (the bench card puts it in the name row).
    fn balance_block(&self, champion_id: i64, compact: bool) -> Div {
        let id = champion_id.unsigned_abs() as u32;
        let mut col = div().w_full().flex().flex_col().gap(px(3.)).min_w(px(0.));
        match self.balances.get(&id) {
            Some(balance) => {
                if !compact {
                    if let Some(badge) = self.balance_badge(balance, false) {
                        col = col.child(div().w_full().flex().flex_row().items_center().child(badge));
                    }
                }
                if !balance.adjustments.is_empty() {
                    col = col.child(self.balance_chips(balance, compact));
                } else if balance.status == "unavailable" {
                    col = col.child(self.balance_status_text("平衡调整暂不可用"));
                } else if balance.status == "none" {
                    col = col.child(self.balance_status_text("无额外平衡调整"));
                }
            }
            None if self.balance_loading => {
                col = col.child(self.balance_status_text("正在读取平衡数据…"));
            }
            None => {
                col = col.child(self.balance_status_text("平衡数据暂不可用"));
            }
        }
        col
    }

    fn balance_source_note(&self) -> Option<Div> {
        let mode = self.balance_mode()?;
        let theme = self.theme;
        let text = match mode {
            BalanceMode::HexAram => {
                let version = self
                    .balances
                    .values()
                    .map(|balance| balance.version.trim())
                    .find(|version| !version.is_empty());
                match version {
                    Some(version) => format!("平衡与梯度数据：RESG · {version}（第三方，仅供参考）"),
                    None => "平衡与梯度数据：RESG（第三方，仅供参考）".to_owned(),
                }
            }
            BalanceMode::Aram => "平衡数据：Meraki Analytics（第三方，仅供参考）".to_owned(),
        };
        Some(div().text_size(px(11.)).text_color(theme.text_subtle()).child(text))
    }

    fn run_action(&mut self, action: MiniAction, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        if !snapshot.connected() {
            return;
        }
        let Some(info) = snapshot.info.clone() else {
            return;
        };
        self.busy = Some(action.busy_label());
        self.feedback = None;
        cx.notify();
        let tx = self.action_tx.clone();
        let cmd_tx = self.cmd_tx.clone();
        std::thread::Builder::new()
            .name("air-mini-action".to_owned())
            .spawn(move || {
                let result = (|| -> Result<(), String> {
                    let client = LcuClient::new(info).map_err(|error| error.to_string())?;
                    match action {
                        MiniAction::PickChampion(action_id, champion_id) => {
                            client.pick_champion(action_id, champion_id).map_err(|error| error.to_string())
                        }
                        MiniAction::BenchSwap(id) => client.bench_swap(id).map_err(|error| error.to_string()),
                        MiniAction::Reroll => client.reroll().map_err(|error| error.to_string()),
                        MiniAction::RerollGrabBack(previous) => {
                            client.reroll().map_err(|error| error.to_string())?;
                            std::thread::sleep(Duration::from_millis(80));
                            let _ = client.bench_swap(previous);
                            Ok(())
                        }
                        MiniAction::SelectSkin(id) => client.select_skin(id).map_err(|error| error.to_string()),
                        MiniAction::AcceptReady => client.accept_ready_check().map_err(|error| error.to_string()),
                        MiniAction::DeclineReady => client.decline_ready_check().map_err(|error| error.to_string()),
                    }
                })();
                let _ = cmd_tx.send(ServiceCmd::RefreshNow);
                let _ = tx.send(ActionMsg::Done { action, result });
            })
            .ok();
    }

    fn finish_action(&mut self, action: MiniAction, result: Result<(), String>, cx: &mut Context<Self>) {
        self.busy = None;
        match result {
            Ok(()) => {
                // Make the skin pick feel instant; the snapshot refresh confirms it.
                if let MiniAction::SelectSkin(id) = action {
                    if let Some(live) = self.snapshot.as_mut().and_then(|snapshot| snapshot.champ_live.as_mut()) {
                        live.selected_skin_id = id;
                    }
                }
                self.feedback = Some((action.done_label().to_owned(), true));
            }
            Err(error) => {
                let detail: String = error.chars().take(72).collect();
                self.feedback = Some((format!("{}失败：{detail}", action.fail_label()), false));
            }
        }
        cx.notify();
    }

    fn phase_hint(&self) -> String {
        match self.snapshot.as_ref() {
            Some(snapshot) if snapshot.connected() => snapshot.phase_label().to_owned(),
            _ => "未连接客户端".to_owned(),
        }
    }

    // ───────────────────────── rendering ─────────────────────────

    fn render_header(&self, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let phase = self.phase_hint();
        div()
            .h(px(46.))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .border_b_1()
            .border_color(with_alpha(theme.border, 0.7))
            .child(
                div()
                    .id("mini-drag")
                    .window_control_area(WindowControlArea::Drag)
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .child(
                        div()
                            .flex_none()
                            .size(px(20.))
                            .rounded(px(6.))
                            .bg(theme.accent())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(12.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(white())
                            .child("A"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("对局小窗"),
                    )
                    .child(
                        div()
                            .flex_none()
                            .h(px(20.))
                            .px(px(8.))
                            .rounded(px(999.))
                            .bg(theme.accent_soft())
                            .flex()
                            .items_center()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.accent())
                            .child(phase),
                    ),
            )
            .child(
                div()
                    .id("mini-hide")
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(40.))
                    .h(px(46.))
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.wash()))
                    .on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.dismiss(cx);
                    }))
                    .child(icons::icon(Icon::Close, 13., theme.text_muted())),
            )
    }

    fn status_strip(&self) -> Option<Div> {
        let theme = self.theme;
        let (text, color) = if let Some(label) = self.busy {
            (label.to_owned(), theme.text_muted())
        } else {
            let (text, ok) = self.feedback.as_ref()?;
            (text.clone(), if *ok { theme.success() } else { theme.danger() })
        };
        Some(
            div()
                .flex_none()
                .px(px(12.))
                .py(px(7.))
                .bg(theme.wash())
                .border_t_1()
                .border_color(with_alpha(theme.border, 0.6))
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(text),
        )
    }

    fn section_card(&self, title: &'static str, aside: String) -> Div {
        let theme = self.theme;
        ui::card(&theme)
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child(title),
                    )
                    .child(
                        div()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .text_size(px(14.))
                            .text_color(theme.text_subtle())
                            .child(aside),
                    ),
            )
    }

    fn icon_tile(&self, champion_id: i64, size: f32, border: gpui::Rgba) -> Div {
        let theme = self.theme;
        let frame = div()
            .flex_none()
            .size(px(size))
            .rounded(px((size * 0.22).max(5.)))
            .border_1()
            .border_color(border)
            .overflow_hidden()
            .bg(with_alpha(theme.text, 0.06))
            .flex()
            .items_center()
            .justify_center();
        match assets::existing_champion_icon(champion_id.unsigned_abs() as u32) {
            Some(path) => frame.child(img(path).size(px(size)).object_fit(gpui::ObjectFit::Cover)),
            None => frame.child(
                div()
                    .text_size(px(size * 0.32))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_subtle())
                    .child("英"),
            ),
        }
    }

    fn bench_tile(&self, champion_id: i64, live: &ChampSelectLive, cx: &mut Context<Self>) -> GpuiStateful<Div> {
        let theme = self.theme;
        let swappable = self.busy.is_none() && live.can_swap(champion_id);
        let border = if swappable { with_alpha(theme.border, 1.0) } else { with_alpha(theme.border, 0.6) };
        let mut tile = div()
            .id(("bench-tile", champion_id.unsigned_abs() as usize))
            .rounded(px(11.))
            .p(px(2.))
            .border_1()
            .border_color(border)
            .child(self.icon_tile(champion_id, 46., with_alpha(theme.border, 0.8)));
        if swappable {
            tile = tile
                .cursor_pointer()
                .hover(move |style| style.border_color(theme.accent()).bg(theme.accent_soft()))
                .on_click(cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.run_action(MiniAction::BenchSwap(champion_id), cx);
                }));
        } else {
            tile = tile.opacity(0.45);
        }
        tile
    }

    /// Compact two-column bench card: champion name, tier badge and balance chips.
    fn bench_card(&self, champion_id: i64, live: &ChampSelectLive, cx: &mut Context<Self>) -> GpuiStateful<Div> {
        let theme = self.theme;
        let swappable = self.busy.is_none() && live.can_swap(champion_id);
        let border = if swappable { with_alpha(theme.border, 1.0) } else { with_alpha(theme.border, 0.6) };
        let id = champion_id.unsigned_abs() as u32;
        let name = self
            .balance_names
            .get(&id)
            .cloned()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| format!("英雄 {id}"));
        let badge = self
            .balances
            .get(&id)
            .and_then(|balance| self.balance_badge(balance, true));
        let mut card = div()
            .id(("bench-tile", champion_id.unsigned_abs() as usize))
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(5.))
            .p(px(5.))
            .rounded(px(11.))
            .border_1()
            .border_color(border)
            .child(self.icon_tile(champion_id, 32., with_alpha(theme.border, 0.8)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(3.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if swappable { theme.text() } else { theme.text_muted() })
                                    .child(name),
                            )
                            .children(badge),
                    )
                    .child(self.balance_block(champion_id, true)),
            );
        if swappable {
            card = card
                .cursor_pointer()
                .hover(move |style| style.border_color(theme.accent()).bg(theme.accent_soft()))
                .on_click(cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.run_action(MiniAction::BenchSwap(champion_id), cx);
                }));
        } else {
            card = card.opacity(0.55);
        }
        card
    }

    fn skin_tile(&self, skin: &SkinOption, selected: bool, enabled: bool, cx: &mut Context<Self>) -> GpuiStateful<Div> {
        let theme = self.theme;
        let preview = match assets::existing_skin_tile(skin.id) {
            Some(path) => div()
                .size_full()
                .child(img(path).size_full().object_fit(gpui::ObjectFit::Cover)),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(with_alpha(theme.text, 0.06))
                .text_size(px(12.))
                .text_color(theme.text_subtle())
                .child("加载中"),
        };
        let mut tile = div()
            .id(("skin-tile", skin.id.unsigned_abs() as usize))
            .flex()
            .flex_col()
            .gap(px(4.))
            .w(px(90.))
            .child(
                div()
                    .w_full()
                    .h(px(48.))
                    .rounded(px(9.))
                    .border_2()
                    .border_color(if selected { theme.accent() } else { with_alpha(theme.border, 0.9) })
                    .overflow_hidden()
                    .bg(with_alpha(theme.text, 0.05))
                    .child(preview),
            )
            .child(
                div()
                    .w_full()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(14.))
                    .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                    .text_color(if selected { theme.accent() } else { theme.text_muted() })
                    .child(skin.name.clone()),
            );
        if enabled && !selected && self.busy.is_none() {
            let skin_id = skin.id;
            tile = tile
                .cursor_pointer()
                .hover(move |style| style.opacity(0.88))
                .on_click(cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.run_action(MiniAction::SelectSkin(skin_id), cx);
                }));
        }
        tile
    }

    fn pick_choice_tile(
        &self,
        choice: &ChampionChoice,
        live: &ChampSelectLive,
        cx: &mut Context<Self>,
    ) -> GpuiStateful<Div> {
        let theme = self.theme;
        let enabled = self.busy.is_none() && live.can_pick(choice.champion_id);
        let action_id = live.pick_action_id;
        let champion_id = choice.champion_id;
        let mut tile = div()
            .id(("pick-choice", champion_id.unsigned_abs() as usize))
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .p(px(8.))
            .rounded(px(12.))
            .border_1()
            .border_color(with_alpha(theme.border, 1.0))
            .bg(with_alpha(theme.text, 0.02))
            .child(self.icon_tile(champion_id, 64., with_alpha(theme.accent, 0.35)))
            .child(
                div().w_full().flex().justify_center().child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text())
                        .child(choice.name.clone()),
                ),
            );
        if self.balance_mode().is_some() {
            tile = tile.child(self.balance_block(champion_id, false));
        }
        if enabled {
            tile = tile
                .cursor_pointer()
                .hover(move |style| style.border_color(theme.accent()).bg(theme.accent_soft()))
                .on_click(cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.run_action(MiniAction::PickChampion(action_id, champion_id), cx);
                    },
                ));
        } else {
            tile = tile.opacity(0.45);
        }
        tile
    }

    /// Toggle row for auto-accept; shown in the ready-check and lounge panels.
    fn auto_accept_toggle(&self, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.))
            .p(px(10.))
            .rounded(px(10.))
            .bg(with_alpha(theme.text, 0.04))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("自动接受对局"),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(theme.text_subtle())
                            .line_height(px(15.))
                            .child("开启后确认对局会自动接受（每次确认只执行一次）"),
                    ),
            )
            .child(
                ui::toggle(&theme, "mini-toggle-auto-accept", self.auto_accept).on_click(cx.listener(
                    |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.toggle_auto_accept(cx);
                    },
                )),
            )
    }

    fn toggle_auto_accept(&mut self, cx: &mut Context<Self>) {
        self.auto_accept = !self.auto_accept;
        let _ = self.auto_tx.send(self.auto_accept);
        cx.notify();
    }

    fn render_champ_select(&self, live: &ChampSelectLive, cx: &mut Context<Self>) -> Vec<Div> {
        let theme = self.theme;
        let mut cards: Vec<Div> = Vec::new();
        let picking = live.picking_subset();

        // Current champion + reroll controls.
        let champion_name = if !live.current_champion_name.trim().is_empty() {
            live.current_champion_name.clone()
        } else if live.current_champion_id > 0 {
            format!("英雄 {}", live.current_champion_id)
        } else {
            "尚未选择英雄".to_owned()
        };
        let phase = live.phase_label();
        let sidebar = ui::card(&theme)
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(self.icon_tile(live.current_champion_id, 56., with_alpha(theme.accent, 0.5)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text())
                                    .child(champion_name),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .whitespace_nowrap()
                                            .text_size(px(12.))
                                            .text_color(theme.text_subtle())
                                            .child(if phase.is_empty() { "当前英雄".to_owned() } else { format!("当前英雄 · {phase}") }),
                                    )
                                    .children(picking.then(|| {
                                        div()
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.accent())
                                            .child("请选择一位英雄")
                                    }))
                                    .children((!picking && live.can_use_bench() && !live.bench.is_empty()).then(|| {
                                        div()
                                            .whitespace_nowrap()
                                            .text_size(px(14.))
                                            .text_color(theme.accent())
                                            .child("点击备战席即可切换")
                                    })),
                            ),
                    ),
            );

        let mut sidebar = sidebar;
        if self.balance_mode().is_some() && live.current_champion_id > 0 {
            sidebar = sidebar
                .child(ui::divider(&theme))
                .child(self.balance_block(live.current_champion_id, false));
        }
        if live.show_reroll() {
            let can_reroll = self.busy.is_none() && live.can_reroll();
            let label = format!("重随 · 剩 {}", live.rerolls_remaining);
            let mut reroll = ui::button(&theme, "mini-reroll", label, true);
            if can_reroll {
                reroll = reroll.on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.run_action(MiniAction::Reroll, cx);
                }));
            } else {
                reroll = reroll.opacity(0.45);
            }
            let mut row = div().flex().flex_row().items_center().gap(px(8.)).child(reroll);
            if live.can_reroll() && live.current_champion_id > 0 {
                let previous = live.current_champion_id;
                let mut grab = ui::button(&theme, "mini-reroll-grab", "重随并取回", false);
                if self.busy.is_none() {
                    grab = grab.on_click(cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.run_action(MiniAction::RerollGrabBack(previous), cx);
                    }));
                }
                row = row.child(grab);
            }
            sidebar = sidebar.child(row);
        }
        cards.push(sidebar);

        // Subset-pick choices (海克斯大乱斗 选用阶段): click one card to pick it.
        if picking {
            let mut card = self.section_card(
                "选择英雄",
                format!("{} 位可选 · 点击一次即可选用", live.subset_champions.len()),
            );
            for chunk in live.subset_champions.chunks(2) {
                let tiles: Vec<GpuiStateful<Div>> =
                    chunk.iter().map(|choice| self.pick_choice_tile(choice, live, cx)).collect();
                card = card.child(div().flex().flex_row().gap(px(8.)).children(tiles));
            }
            cards.push(card);
        }

        // Bench champions.
        if live.bench_enabled && (!picking || !live.bench.is_empty()) {
            let aside = if live.can_use_bench() {
                format!("{} 位可换", live.bench.len())
            } else {
                "等待可切换阶段".to_owned()
            };
            let mut card = self.section_card("备战席", aside);
            if live.bench.is_empty() {
                card = card.child(
                    div()
                        .text_size(px(14.))
                        .text_color(theme.text_subtle())
                        .child("备战席上暂时没有其他英雄"),
                );
            } else if self.balance_mode().is_some() {
                for chunk in live.bench.chunks(2) {
                    let tiles: Vec<GpuiStateful<Div>> =
                        chunk.iter().map(|bench| self.bench_card(bench.champion_id, live, cx)).collect();
                    card = card.child(div().w_full().flex().flex_row().items_start().gap(px(6.)).children(tiles));
                }
                if let Some(note) = self.balance_source_note() {
                    card = card.child(note);
                }
            } else {
                for chunk in live.bench.chunks(5) {
                    let tiles: Vec<GpuiStateful<Div>> =
                        chunk.iter().map(|bench| self.bench_tile(bench.champion_id, live, cx)).collect();
                    card = card.child(div().flex().flex_row().gap(px(6.)).children(tiles));
                }
            }
            cards.push(card);
        }

        // Skins: one-click tile grid instead of a dropdown.
        let aside = if live.current_champion_id <= 0 {
            "选择英雄后可选".to_owned()
        } else if live.allow_skin_selection {
            format!("{} 款可用 · 点击即用", live.skins.len())
        } else {
            "本局未开放".to_owned()
        };
        let mut skins_card = self.section_card("皮肤", aside);
        if live.current_champion_id <= 0 {
            skins_card = skins_card.child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_subtle())
                    .child(if picking { "选择英雄后即可在此切换皮肤" } else { "尚未选择英雄，暂无可用皮肤" }),
            );
        } else if !live.allow_skin_selection {
            skins_card = skins_card.child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_subtle())
                    .child("当前对局未开放皮肤选择"),
            );
        } else if live.skins.is_empty() {
            skins_card = skins_card.child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_subtle())
                    .child("正在读取当前英雄的可用皮肤…"),
            );
        } else {
            let has_chromas = live.skins.iter().any(|s| s.is_child);
            if has_chromas {
                let skin_count = live.skins.iter().filter(|s| !s.is_child).count();
                let chroma_count = live.skins.iter().filter(|s| s.is_child).count();
                let mut filter_row = div().flex().flex_row().items_center().gap(px(5.));
                for (index, (filter, label)) in [
                    (SkinFilter::All, format!("全部 {}", live.skins.len())),
                    (SkinFilter::Skins, format!("皮肤 {skin_count}")),
                    (SkinFilter::Chromas, format!("炫彩 {chroma_count}")),
                ]
                .into_iter()
                .enumerate()
                {
                    let active = self.skin_filter == filter;
                    filter_row = filter_row.child(
                        ui::mini_chip(&theme, ("mini-skin-filter", index), label, active).h(px(22.)).px(px(8.)).text_size(px(11.5)).on_click(
                            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                this.skin_filter = filter;
                                cx.notify();
                            }),
                        ),
                    );
                }
                skins_card = skins_card.child(filter_row);
            }
            let filtered: Vec<&SkinOption> = live
                .skins
                .iter()
                .filter(|skin| match self.skin_filter {
                    SkinFilter::All => true,
                    SkinFilter::Skins => !skin.is_child,
                    SkinFilter::Chromas => skin.is_child,
                })
                .collect();
            let enabled = live.allow_skin_selection;
            for chunk in filtered.chunks(3) {
                let tiles: Vec<GpuiStateful<Div>> = chunk
                    .iter()
                    .map(|skin| self.skin_tile(skin, live.selected_skin_id == skin.id, enabled, cx))
                    .collect();
                skins_card = skins_card.child(div().flex().flex_row().gap(px(8.)).children(tiles));
            }
        }
        cards.push(skins_card);
        cards
    }

    fn render_ready_check(&self, ready: Option<&ReadyCheckInfo>, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let accepted = ready.is_some_and(ReadyCheckInfo::accepted);
        let declined = ready.is_some_and(ReadyCheckInfo::declined);
        let (title, detail) = if accepted {
            ("已接受对局", "等待其他玩家确认，仍可拒绝本局。")
        } else if declined {
            ("已拒绝对局", "本局已取消，可以重新接受。")
        } else {
            ("已找到对局", "请确认是否接受对局。")
        };
        let busy = self.busy.is_some();
        let mut accept = ui::button(&theme, "mini-accept", "接受对局", true).w_full();
        if !busy && !accepted {
            accept = accept.on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.run_action(MiniAction::AcceptReady, cx);
            }));
        } else {
            accept = accept.opacity(0.5);
        }
        let mut decline = ui::button(&theme, "mini-decline", "拒绝对局", false).w_full();
        if !busy && !declined {
            decline = decline.on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.run_action(MiniAction::DeclineReady, cx);
            }));
        } else {
            decline = decline.opacity(0.5);
        }
        ui::card(&theme)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text())
                    .child(title),
            )
            .child(div().text_size(px(12.)).text_color(theme.text_muted()).child(detail))
            .child(self.auto_accept_toggle(cx))
            .child(div().flex().flex_col().gap(px(8.)).child(accept).child(decline))
    }

    fn render_lounge(&self, phase: &str, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let (title, detail) = match phase {
            "Matchmaking" => ("正在匹配对局…", "匹配成功后会在这里提示接受或拒绝。"),
            _ => ("房间等待中", "开始匹配或进入英雄选择后，这里会出现快捷操作。"),
        };
        ui::card(&theme)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text())
                    .child(title),
            )
            .child(div().text_size(px(12.)).text_color(theme.text_muted()).child(detail))
            .child(self.auto_accept_toggle(cx))
    }

    fn render_placeholder(&self) -> Div {
        let theme = self.theme;
        ui::card(&theme).p(px(16.)).child(
            div()
                .text_size(px(12.))
                .text_color(theme.text_muted())
                .child(match &self.snapshot {
                    None => "正在读取客户端状态…",
                    Some(snapshot) if !snapshot.connected() => "未连接英雄联盟客户端。",
                    _ => "等待进入房间、匹配、确认对局或英雄选择阶段。",
                }),
        )
    }
}

fn balance_short_label(label: &str) -> &str {
    match label {
        "造成伤害" => "伤害",
        "承受伤害" => "承伤",
        "治疗效果" => "治疗",
        "护盾效果" => "护盾",
        "技能急速" => "急速",
        "韧性" => "韧性",
        "攻击速度" => "攻速",
        "施法资源回复" => "回蓝",
        other => other,
    }
}

impl Render for MiniView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        if !self.close_hook_installed {
            self.close_hook_installed = true;
            let quit_flag = self.quit_flag.clone();
            let tx = self.action_tx.clone();
            window.on_window_should_close(cx, move |_window, _cx| {
                if quit_flag.get() {
                    return true;
                }
                let _ = tx.send(ActionMsg::Dismiss);
                false
            });
        }

        let header = self.render_header(cx);
        let strip = self.status_strip();
        let snapshot = self.snapshot.clone();
        let body: Div = match snapshot.as_ref() {
            Some(snapshot) if snapshot.connected() => match snapshot.phase.as_str() {
                "ChampSelect" => match &snapshot.champ_live {
                    Some(live) => div().flex().flex_col().gap(px(10.)).children(self.render_champ_select(live, cx)),
                    None => self.render_placeholder(),
                },
                "ReadyCheck" => self.render_ready_check(snapshot.ready_check.as_ref(), cx),
                phase @ ("Lobby" | "Matchmaking") => self.render_lounge(phase, cx),
                _ => self.render_placeholder(),
            },
            _ => self.render_placeholder(),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.bg())
            .text_color(theme.text())
            .font_family(FONT_UI)
            .child(header)
            .child(
                div()
                    .id("mini-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .child(div().p(px(12.)).child(body)),
            )
            // Pinned footer so action feedback never shifts the tiles above.
            .children(strip)
    }
}
