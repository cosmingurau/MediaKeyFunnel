//! "Start with Windows": a Task Scheduler sign-in task starts the app right after sign-in; plain "Run" entries are held back by Windows'
//! startup-app delay (tens of seconds). If the task can't be created, the normal sign-in entry is used instead.
use crate::{app::*, util::*};
use std::{
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::*,
    },
};

const TASK: &str = "Media Key Funnel";
const LOGIN_ARG: &str = "--hidden";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const APPROVED_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";

pub fn exe_path() -> String { std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default() }

fn exe_dir() -> String { std::path::Path::new(&exe_path()).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default() }

fn schtasks(args: &[&str]) -> (bool, String) {
    let Ok(mut c) = Command::new("schtasks.exe").args(args).creation_flags(0x0800_0000).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
    else { return (false, "could not start schtasks.exe".into()) };
    let t0 = Instant::now();
    loop {
        match c.try_wait() {
            Ok(Some(st)) => {
                let out = c.wait_with_output().map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))).unwrap_or_default();
                return (st.success(), out.trim().to_string());
            }
            Ok(None) if t0.elapsed() < Duration::from_secs(15) => std::thread::sleep(Duration::from_millis(40)),
            _ => { let _ = c.kill(); return (false, "timed out".into()); }
        }
    }
}

fn xml_esc(v: &str) -> String { v.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

fn task_xml() -> String {
    let domain = std::env::var("USERDOMAIN").or_else(|_| std::env::var("COMPUTERNAME")).unwrap_or_default();
    let user = xml_esc(&format!("{}\\{}", domain, std::env::var("USERNAME").unwrap_or_default()));
    format!(r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Media Key Funnel when you sign in.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId><Delay>PT3S</Delay></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable><AllowHardTerminate>true</AllowHardTerminate>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority><Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>{}</Command><Arguments>{LOGIN_ARG}</Arguments><WorkingDirectory>{}</WorkingDirectory></Exec></Actions>
</Task>"#, xml_esc(&exe_path()), xml_esc(&exe_dir()))
}

// ---- the plain sign-in entry (HKCU Run)
fn run_value() -> String { format!("\"{}\" {LOGIN_ARG}", exe_path()) }

/// The text of our value in the sign-in (Run) key, if there is one.
fn run_entry() -> Option<String> {
    unsafe {
        let key = wide(RUN_KEY);
        let mut h = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), None, KEY_QUERY_VALUE, &mut h) != ERROR_SUCCESS { return None; }
        let name = wide(TASK);
        let mut buf = vec![0u8; 2048];
        let mut len = buf.len() as u32;
        let r = RegQueryValueExW(h, PCWSTR(name.as_ptr()), None, None, Some(buf.as_mut_ptr()), Some(&mut len));
        let _ = RegCloseKey(h);
        if r != ERROR_SUCCESS { return None; }
        let u: Vec<u16> = buf[..len as usize].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        Some(String::from_utf16_lossy(&u))
    }
}

fn login_item_get() -> bool {
    unsafe {
        let name = wide(TASK);
        if run_entry().map(|v| v.to_lowercase()) != Some(run_value().to_lowercase()) { return false; }
        // switched off by the user in Settings > Apps > Startup (or Task Manager)?
        let ak = wide(APPROVED_KEY);
        let mut h2 = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(ak.as_ptr()), None, KEY_QUERY_VALUE, &mut h2) == ERROR_SUCCESS {
            let mut b = [0u8; 12];
            let mut l = b.len() as u32;
            let ok = RegQueryValueExW(h2, PCWSTR(name.as_ptr()), None, None, Some(b.as_mut_ptr()), Some(&mut l)) == ERROR_SUCCESS && l > 0;
            let _ = RegCloseKey(h2);
            if ok && b[0] & 1 == 1 { return false; }
        }
        true
    }
}

fn login_item_set(on: bool) {
    unsafe {
        let key = wide(RUN_KEY);
        let mut h = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut h, None) != ERROR_SUCCESS { return; }
        let name = wide(TASK);
        if on {
            let v: Vec<u8> = wide(&run_value()).iter().flat_map(|c| c.to_le_bytes()).collect();
            let _ = RegSetValueExW(h, PCWSTR(name.as_ptr()), None, REG_SZ, Some(&v));
        } else {
            let _ = RegDeleteValueW(h, PCWSTR(name.as_ptr()));
        }
        let _ = RegCloseKey(h);
    }
}

/// At startup: learn whether the sign-in task (or the fallback entry) really exists, and repair a task whose program has been moved or deleted.
pub fn sync() {
    let (q, why) = schtasks(&["/Query", "/TN", TASK]);
    let item = login_item_get();
    let entry = run_entry();
    let recorded = st().cfg.autostart_path.clone();
    log(&format!("autostart: task {} | sign-in entry {} | recorded {}", if q { "present".to_string() } else { format!("absent ({})", why.chars().take(90).collect::<String>()) },
        match (&entry, item) { (None, _) => "absent", (Some(_), true) => "present", (Some(_), false) => "present but different or switched off in Windows" },
        if recorded.is_empty() { "-" } else { &recorded }));
    // Switched on once (the settings remember it) but neither the task nor the entry exists any more: an update, a cleaner or a
    // profile reset removed it. The person never switched it off (that clears the record), so put it back.
    if !q && entry.is_none() && !recorded.is_empty() {
        log("autostart: it was on but has disappeared from Windows: switching it back on");
        set(true);
        return;
    }
    let on = q || item;
    { st().autostart_on = on; }
    let me = exe_path();
    let stale = on && !recorded.is_empty() && recorded != me && !std::path::Path::new(&recorded).exists();
    if stale { log(&format!("autostart pointed at a missing file ({recorded}): re-registering for this copy")); }
    // Only the plain sign-in entry exists (the installer puts it back after replacing the Electron version): upgrade it to the
    // sign-in task, which starts right after sign-in instead of waiting in Windows' startup queue.
    let upgrade = item && !q && !stale;
    if upgrade { log("autostart: replacing the plain sign-in entry with a sign-in task"); }
    if stale || upgrade { set(true); }
}

/// The Electron build recorded that autostart was on; its uninstaller removes the task, so switch it back on for this build.
pub fn restore_after_migration() {
    let was_on = !st().cfg.autostart_path.is_empty();
    if was_on && !st().autostart_on { log("autostart: restoring the setting from the previous version"); set(true); }
}

pub fn set(v: bool) {
    if !v {
        let _ = schtasks(&["/Delete", "/TN", TASK, "/F"]);                // harmless if there is none
        login_item_set(false);
        { let mut s = st(); s.autostart_on = false; s.cfg.autostart_path.clear(); }
        save();
        log("autostart: off");
        return;
    }
    let f = data_dir().join("autostart-task.xml");
    let mut r = (false, "not attempted".to_string());
    let _ = std::fs::create_dir_all(data_dir());
    let mut bytes = vec![0xFFu8, 0xFE];
    bytes.extend(task_xml().encode_utf16().flat_map(|c| c.to_le_bytes()));
    if std::fs::write(&f, bytes).is_ok() { r = schtasks(&["/Create", "/TN", TASK, "/XML", &f.to_string_lossy(), "/F"]); }
    let _ = std::fs::remove_file(&f);
    if r.0 { login_item_set(false); log("autostart: scheduled logon task"); }
    else { login_item_set(true); log(&format!("autostart: sign-in entry (task refused: {})", r.1.chars().take(160).collect::<String>())); }
    { let mut s = st(); s.autostart_on = true; s.cfg.autostart_path = exe_path(); }
    save();
}
