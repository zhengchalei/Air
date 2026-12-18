//! Finding a running League Client.
//!
//! Three sources are tried in order: explicit environment overrides (handy for
//! tests and for a client started on a custom port), the `lockfile` written
//! next to `LeagueClientUx.exe`, and finally the process command line.
//!
//! On Windows the command line is read with a ToolHelp process snapshot plus
//! `NtQueryInformationProcess(ProcessCommandLineInformation)`. Unlike WMI/CIM,
//! the native query works with `PROCESS_QUERY_LIMITED_INFORMATION`, so Air can
//! still read the arguments of a WeGame-launched client that runs elevated
//! while Air itself runs as a normal user. WMI is kept only as a fallback.

use std::path::Path;

/// Where the client address came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoverySource {
    /// `AIR_LCU_PORT` + `AIR_LCU_TOKEN` environment vairbles.
    Env,
    /// A `lockfile` beside the client executable.
    Lockfile,
    /// `--app-port` / `--remoting-auth-token` on the `LeagueClientUx.exe` command line.
    CommandLine,
}

impl DiscoverySource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Env => "环境变量",
            Self::Lockfile => "lockfile",
            Self::CommandLine => "进程命令行",
        }
    }
}

/// Enough to reach the LCU: its loopback port, the Basic-auth token and the PID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientInfo {
    pub port: u16,
    pub token: String,
    pub pid: u32,
    pub source: DiscoverySource,
}

impl ClientInfo {
    /// `127.0.0.1:port` displayed in the UI.
    pub fn endpoint(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }
}

/// Why a discovery attempt did not produce usable credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoverFailure {
    /// Neither a client process nor a readable lockfile was found.
    NotRunning,
    /// `LeagueClientUx.exe` is alive but its command line could not be read.
    ///
    /// WeGame normally launches the client elevated, and Windows hides the
    /// command line of a higher-integrity process from a non-elevated caller,
    /// so Air needs to run as administrator in that setup.
    CredentialsUnreadable,
}

impl DiscoverFailure {
    /// Short Chinese hint shown under the connection badge.
    pub fn hint(self) -> &'static str {
        match self {
            Self::NotRunning => "未检测到运行中的客户端，请启动 WeGame 或英雄联盟客户端",
            Self::CredentialsUnreadable => "检测到客户端，但读取连接信息失败：请尝试以管理员身份运行 Air",
        }
    }
}

/// Known places a League install keeps its `lockfile` on this machine class.
const LOCKFILE_CANDIDATES: &[&str] = &[
    r"C:\Riot Games\League of Legends\lockfile",
    r"C:\WeGameApps\英雄联盟\LeagueClient\lockfile",
    r"D:\WeGameApps\英雄联盟\LeagueClient\lockfile",
    r"D:\Riot Games\League of Legends\lockfile",
    r"E:\Riot Games\League of Legends\lockfile",
];

/// Parse the five colon-separated fields: `name:pid:port:token:protocol`.
pub fn parse_lockfile(text: &str) -> Option<ClientInfo> {
    let mut parts = text.trim().split(':');
    let _name = parts.next()?;
    let pid = parts.next()?.trim().parse::<u32>().ok()?;
    let port = parts.next()?.trim().parse::<u16>().ok()?;
    let token = parts.next()?.trim();
    if token.is_empty() || port == 0 {
        return None;
    }
    Some(ClientInfo { port, token: token.to_owned(), pid, source: DiscoverySource::Lockfile })
}

/// Pull `flag=value` out of a command line; stops at whitespace or a quote.
fn flag_value<'a>(line: &'a str, flag: &str) -> Option<&'a str> {
    let start = line.find(flag)? + flag.len();
    let rest = &line[start..];
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
        .unwrap_or(rest.len());
    let value = &rest[..end];
    (!value.is_empty()).then_some(value)
}

/// Parse `--app-port=… --remoting-auth-token=… --app-pid=…` from a process command line.
pub fn parse_command_line(line: &str) -> Option<ClientInfo> {
    let port = flag_value(line, "--app-port=")?.parse::<u16>().ok()?;
    let token = flag_value(line, "--remoting-auth-token=")?;
    let pid = flag_value(line, "--app-pid=").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    if port == 0 {
        return None;
    }
    Some(ClientInfo { port, token: token.to_owned(), pid, source: DiscoverySource::CommandLine })
}

fn read_lockfile(path: &Path) -> Option<ClientInfo> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_lockfile(&text)
}

/// Find a running client, if there is one. Cheap enough to call every few seconds.
pub fn discover() -> Option<ClientInfo> {
    discover_detailed().ok()
}

/// Like [`discover`], but explains why nothing was found so the UI can tell
/// "no client" apart from "client is running but needs elevation".
pub fn discover_detailed() -> Result<ClientInfo, DiscoverFailure> {
    if std::env::var("AIR_DEMO").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true")) {
        return Err(DiscoverFailure::NotRunning);
    }

    // 1. Explicit override, mainly for tests and custom ports.
    if let (Ok(port), Ok(token)) = (std::env::var("AIR_LCU_PORT"), std::env::var("AIR_LCU_TOKEN")) {
        if let Ok(port) = port.trim().parse::<u16>() {
            if port > 0 && !token.trim().is_empty() {
                return Ok(ClientInfo {
                    port,
                    token: token.trim().to_owned(),
                    pid: 0,
                    source: DiscoverySource::Env,
                });
            }
        }
    }

    // 2. Lockfile paths.
    if let Ok(custom) = std::env::var("AIR_LCU_LOCKFILE") {
        if let Some(info) = read_lockfile(Path::new(custom.trim())) {
            return Ok(info);
        }
    }
    for candidate in LOCKFILE_CANDIDATES {
        if let Some(info) = read_lockfile(Path::new(candidate)) {
            return Ok(info);
        }
    }

    // 3. Process command line (Windows only). WeGame ships a client that often
    //    runs elevated, and its lockfile can stay empty, so this probe also
    //    reports "process exists but command line is hidden".
    #[cfg(windows)]
    {
        match discover_via_process() {
            ProcessProbe::Found(info) => return Ok(info),
            ProcessProbe::Unreadable => return Err(DiscoverFailure::CredentialsUnreadable),
            ProcessProbe::Absent => {}
        }
    }

    Err(DiscoverFailure::NotRunning)
}

/// Outcome of asking WMI for the `LeagueClientUx.exe` command line.
#[cfg(windows)]
enum ProcessProbe {
    Found(ClientInfo),
    /// A process exists, but its command line is empty or lacks the flags.
    Unreadable,
    Absent,
}

/// Pick the first process whose command line carries the LCU flags.
#[cfg(any(windows, test))]
fn interpret_process_lines(lines: &[(u32, String)]) -> ProcessProbe {
    let mut saw_process = false;
    for (_, command_line) in lines {
        saw_process = true;
        if let Some(info) = parse_command_line(command_line) {
            return ProcessProbe::Found(info);
        }
    }
    if saw_process {
        ProcessProbe::Unreadable
    } else {
        ProcessProbe::Absent
    }
}

/// Interpret the `pid|command line` lines printed by the CIM query. Split out
/// so the decision logic is testable without spawning PowerShell.
#[cfg(any(windows, test))]
fn interpret_process_output(text: &str) -> ProcessProbe {
    let lines: Vec<(u32, String)> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (pid, command_line) = line.split_once('|').map_or(("", line), |(pid, rest)| (pid, rest));
            (pid.trim().parse::<u32>().unwrap_or(0), command_line.to_owned())
        })
        .collect();
    interpret_process_lines(&lines)
}

/// Native command-line reader for `LeagueClientUx.exe`.
///
/// Two steps, both allowed for a normal user process:
/// 1. a ToolHelp snapshot lists processes named `LeagueClientUx.exe`;
/// 2. `NtQueryInformationProcess(ProcessCommandLineInformation)` on a handle
///    opened with `PROCESS_QUERY_LIMITED_INFORMATION` returns the full command
///    line even when the target runs elevated (WMI returns an empty string).
#[cfg(windows)]
mod native_cmdline {
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;

    #[repr(C)]
    struct UnicodeString {
        length: u16,
        maximum_length: u16,
        buffer: *const u16,
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(
            process_handle: *mut c_void,
            process_information_class: u32,
            process_information: *mut c_void,
            process_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
    }

    fn utf16_name(buffer: &[u16]) -> String {
        let len = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..len])
    }

    /// PIDs of every running `LeagueClientUx.exe`, or `None` when the snapshot fails.
    pub fn client_process_ids() -> Option<Vec<u32>> {
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
                return None;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut pids = Vec::new();
            let mut next = Process32FirstW(snapshot, &mut entry) != 0;
            while next {
                if utf16_name(&entry.szExeFile).eq_ignore_ascii_case("LeagueClientUx.exe") {
                    pids.push(entry.th32ProcessID);
                }
                next = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
            Some(pids)
        }
    }

    /// Full command line of one process, or `None` if it cannot be read.
    pub fn read_command_line(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buffer = vec![0u16; 4096];
            let mut returned = 0_u32;
            let status = NtQueryInformationProcess(
                handle.cast(),
                PROCESS_COMMAND_LINE_INFORMATION,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * std::mem::size_of::<u16>()) as u32,
                &mut returned,
            );
            CloseHandle(handle);
            if status != 0 {
                return None;
            }
            let info = std::ptr::read_unaligned(buffer.as_ptr().cast::<UnicodeString>());
            if info.length == 0 || info.buffer.is_null() {
                return None;
            }
            let units = std::slice::from_raw_parts(info.buffer, usize::from(info.length) / 2);
            Some(String::from_utf16_lossy(units))
        }
    }
}

/// Probe `LeagueClientUx.exe`: prefer the native command-line reader (works
/// for elevated WeGame clients from a normal-privilege process), then CIM.
#[cfg(windows)]
fn discover_via_process() -> ProcessProbe {
    let mut saw_process = false;
    if let Some(pids) = native_cmdline::client_process_ids() {
        if pids.is_empty() {
            // No client at all: don't pay for a PowerShell/CIM round trip.
            return ProcessProbe::Absent;
        }
        saw_process = true;
        let lines: Vec<(u32, String)> = pids
            .into_iter()
            .map(|pid| (pid, native_cmdline::read_command_line(pid).unwrap_or_default()))
            .collect();
        let found = interpret_process_lines(&lines);
        if matches!(found, ProcessProbe::Found(_)) {
            return found;
        }
    }
    // Either the snapshot failed or the native query came back empty: give
    // WMI/CIM a chance (it works when the client runs at the same integrity).
    match discover_via_cim() {
        ProcessProbe::Found(info) => ProcessProbe::Found(info),
        ProcessProbe::Unreadable => ProcessProbe::Unreadable,
        ProcessProbe::Absent if saw_process => ProcessProbe::Unreadable,
        ProcessProbe::Absent => ProcessProbe::Absent,
    }
}

/// Read `LeagueClientUx.exe`'s command line through CIM/WMI without flashing a console.
#[cfg(windows)]
fn discover_via_cim() -> ProcessProbe {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // Doubled single quotes keep the WQL filter intact without any `"` that
    // Windows PowerShell would re-parse when the script arrives as one argv.
    let script = "Get-CimInstance Win32_Process -Filter 'Name=''LeagueClientUx.exe''' | ForEach-Object { '{0}|{1}' -f $_.ProcessId, $_.CommandLine }";
    // Resolve the full path: a launcher with a trimmed PATH (or Air started
    // from a minimal environment) would otherwise fail to find `powershell`.
    let powershell = std::env::var_os("SystemRoot")
        .map(|root| Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .filter(|exe| exe.exists())
        .map_or_else(|| std::ffi::OsString::from("powershell"), |exe| exe.into_os_string());
    let output = match Command::new(&powershell)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return ProcessProbe::Absent,
    };
    let text = String::from_utf8_lossy(&output.stdout);
    interpret_process_output(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lockfile() {
        let info = parse_lockfile("LeagueClient:12345:54321:AbCdEf_123-xyz:https\n").unwrap();
        assert_eq!(info.port, 54321);
        assert_eq!(info.token, "AbCdEf_123-xyz");
        assert_eq!(info.pid, 12345);
        assert_eq!(info.source, DiscoverySource::Lockfile);
    }

    #[test]
    fn rejects_broken_lockfile() {
        assert!(parse_lockfile("").is_none());
        assert!(parse_lockfile("LeagueClient:abc:54321:tok:https").is_none());
        assert!(parse_lockfile("LeagueClient:1:0:tok:https").is_none());
    }

    #[test]
    fn parses_process_command_line() {
        let line = r#""C:\WeGameApps\英雄联盟\LeagueClient\LeagueClientUx.exe" --riotclient-auth-token=rcTok --riotclient-app-port=50001 --app-port=52341 --remoting-auth-token=aB3-x_Y9 --app-pid=4321 --region=TENCENT"#;
        let info = parse_command_line(line).unwrap();
        assert_eq!(info.port, 52341);
        assert_eq!(info.token, "aB3-x_Y9");
        assert_eq!(info.pid, 4321);
        assert_eq!(info.source, DiscoverySource::CommandLine);
    }

    #[test]
    fn ignores_unrelated_command_lines() {
        assert!(parse_command_line("notepad.exe --app-port=1").is_none());
    }

    #[test]
    fn reports_hidden_command_line() {
        // What WMI returns for a client launched elevated (WeGame default):
        // the row exists, but CommandLine is empty.
        assert!(matches!(interpret_process_output("4396|\r\n"), ProcessProbe::Unreadable));
        // No process at all.
        assert!(matches!(interpret_process_output(""), ProcessProbe::Absent));
        // Still launching: process present, flags not there yet.
        assert!(matches!(interpret_process_output("4396|\"LeagueClientUx.exe\" --region=TENCENT\r\n"), ProcessProbe::Unreadable));
    }

    #[test]
    fn interpret_process_lines_skips_empty_entries() {
        let lines = vec![
            (100, String::new()),
            (200, "\"LeagueClientUx.exe\" --app-port=52341 --remoting-auth-token=t0k --app-pid=200".to_owned()),
        ];
        match interpret_process_lines(&lines) {
            ProcessProbe::Found(info) => {
                assert_eq!(info.port, 52341);
                assert_eq!(info.token, "t0k");
                assert_eq!(info.pid, 200);
            }
            _ => panic!("expected Found"),
        }
    }

    #[test]
    fn reads_command_line_from_process_probe() {
        let out = "4396|\"C:\\LC\\LeagueClientUx.exe\" --app-port=52341 --remoting-auth-token=t0k --app-pid=4396\r\n";
        match interpret_process_output(out) {
            ProcessProbe::Found(info) => {
                assert_eq!(info.port, 52341);
                assert_eq!(info.token, "t0k");
                assert_eq!(info.pid, 4396);
            }
            _ => panic!("expected Found"),
        }
    }
}
