//! Air — a lightweight League of Legends companion client built with Rust and GPUI.

mod app;
mod mini;
mod settings;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod winutil;

use std::time::Duration;

use gpui::{
    App, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, px, size,
};
use gpui_platform::application;

/// Tee log writer: keeps stderr output and appends every line to
/// `%LOCALAPPDATA%\Air\logs\air.log`, so player-query problems can be
/// diagnosed even when the desktop build has no console attached.
struct LogTee {
    file: std::sync::Mutex<Option<std::fs::File>>,
}

impl std::io::Write for LogTee {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stderr().write_all(buf);
        if let Ok(mut guard) = self.file.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = file.write_all(buf);
                let _ = file.flush();
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let _ = std::io::stderr().flush();
        if let Ok(mut guard) = self.file.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = file.flush();
            }
        }
        Ok(())
    }
}

fn open_log_file() -> Option<std::fs::File> {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
    let dir = base.join("Air").join("logs");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("air.log");
    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > 2_000_000) {
        let previous = dir.join("air.log.prev");
        let _ = std::fs::remove_file(&previous);
        let _ = std::fs::rename(&path, &previous);
    }
    std::fs::OpenOptions::new().create(true).append(true).open(&path).ok()
}

/// Open the main window and start the event loop. Blocks until the last window closes.
pub fn run() {
    let options = app::LaunchOptions::from_args();
    let high_frame_rate = if options.demo { false } else { settings::load().high_frame_rate };
    let mut log_builder = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("warn,air_lcu=info,air_app=info"),
    );
    log_builder.target(env_logger::Target::Pipe(Box::new(LogTee {
        file: std::sync::Mutex::new(open_log_file()),
    })));
    let _ = log_builder.try_init();

    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1320.), px(860.)), cx);
        let window_options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1180.), px(700.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Air".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            window_decorations: Some(WindowDecorations::Client),
            app_id: Some("air".into()),
            inactive_frame_interval: if high_frame_rate { None } else { Some(Duration::from_micros(33_333)) },
            low_power_frame_interval: if high_frame_rate { None } else { Some(Duration::from_micros(33_333)) },
            thermal_frame_interval: if high_frame_rate { None } else { Some(Duration::from_micros(16_667)) },
            ..Default::default()
        };
        let result = cx.open_window(window_options, |_window, cx| {
            cx.new(|cx| app::AppView::new(cx, options))
        });
        if let Err(error) = result {
            eprintln!("无法创建窗口: {error}");
            return;
        }
        #[cfg(windows)]
        winutil::apply_main_window_icon();
        cx.activate(true);
    });
}
