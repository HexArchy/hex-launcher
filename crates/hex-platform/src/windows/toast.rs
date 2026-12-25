//! Windows notifications under Hex's own name and icon, with a click that leads back into Hex.
//!
//! The installer's Start menu shortcut carries Hex's app id, which is all Windows asks for. A copy without that shortcut (portable, a
//! development build) goes through PowerShell and its app id instead: no name of ours, no click. There the text goes through environment
//! variables, never into the script, so it cannot inject anything.

#![allow(unsafe_code, reason = "one shell call: is the shortcut there")]
use crate::caps::{Notifier, Support};
use crate::error::Result;
use std::collections::VecDeque;
use std::os::windows::process::CommandExt;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Once, OnceLock};
use std::time::Duration;
use windows::core::{h, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName};
use windows::UI::Notifications::{NotificationSetting, ToastNotification, ToastNotificationManager, ToastNotifier, ToastTemplateType};

/// The bundle identifier: Tauri's installer writes it into the shortcut.
const APP_ID: &str = "local.hex.launcher";
/// Windows tells us of a click only while the notification object is alive.
const CLICKABLE: usize = 8;

const SCRIPT: &str = "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
$x = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02); \
$n = $x.GetElementsByTagName('text'); \
$n.Item(0).AppendChild($x.CreateTextNode($env:HEX_TOAST_TITLE)) | Out-Null; \
$n.Item(1).AppendChild($x.CreateTextNode($env:HEX_TOAST_BODY)) | Out-Null; \
$t = [Windows.UI.Notifications.ToastNotification]::new($x); \
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe').Show($t)";

fn clip(s: &str, n: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(n).collect()
}

type Open = Box<dyn Fn() + Send + Sync>;

struct Job {
    title: String,
    body: String,
    open: Option<Open>,
    /// Windows refused it under our own name.
    refused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Own,
    /// Switched off in Windows' settings: nothing is shown, by no other way either.
    Quiet,
    Fallback,
}

/// Windows answers with an error for an app id it does not know, and it knows an id only after its first notification: a fresh install is
/// told from a copy without a shortcut by looking for the shortcut.
fn way(setting: windows::core::Result<NotificationSetting>, shortcut: impl FnOnce() -> bool) -> Way {
    match setting {
        Ok(NotificationSetting::Enabled) => Way::Own,
        Ok(_) => Way::Quiet,
        Err(_) if shortcut() => Way::Own,
        Err(_) => Way::Fallback,
    }
}

/// Whether the Start menu has an app with this id.
fn in_start_menu(id: &str) -> bool {
    let path = HSTRING::from(format!("shell:AppsFolder\\{id}"));
    // SAFETY: a zero-terminated string that outlives the call; the item is released on drop. COM is up on this thread (`work`).
    unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&path, None::<&IBindCtx>) }.is_ok()
}

fn notifier() -> windows::core::Result<ToastNotifier> {
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))
}

/// The text goes in as text nodes, so nothing in it is markup.
fn content(title: &str, body: &str) -> windows::core::Result<XmlDocument> {
    let x = ToastNotificationManager::GetTemplateContent(ToastTemplateType::ToastText02)?;
    let lines = x.GetElementsByTagName(h!("text"))?;
    for (i, s) in [title, body].into_iter().enumerate() {
        lines.Item(i as u32)?.AppendChild(&x.CreateTextNode(&HSTRING::from(s))?)?;
    }
    Ok(x)
}

fn show_own(to: &ToastNotifier, job: &mut Job) -> windows::core::Result<ToastNotification> {
    let toast = ToastNotification::CreateToastNotification(&content(&job.title, &job.body)?)?;
    if let Some(open) = job.open.take() {
        toast.Activated(&TypedEventHandler::new(move |_, _| {
            open();
            Ok(())
        }))?;
    }
    let (title, body) = (job.title.clone(), job.body.clone());
    toast.Failed(&TypedEventHandler::new(move |_, _| {
        queue(Job { title: title.clone(), body: body.clone(), open: None, refused: true });
        Ok(())
    }))?;
    to.Show(&toast)?;
    Ok(toast)
}

fn show_fallback(job: Job) {
    let _ = std::process::Command::new(super::sysdir::powershell())
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", SCRIPT])
        .env("HEX_TOAST_TITLE", job.title)
        .env("HEX_TOAST_BODY", job.body)
        .creation_flags(0x0800_0000)
        .output();
}

/// One worker, one toast at a time with a gap, so a burst never spawns a pile of PowerShell processes.
fn work(rx: &Receiver<Job>) {
    static TOLD: Once = Once::new();
    let _com = super::audio::Com::new();
    let mut alive = VecDeque::new();
    while let Ok(mut job) = rx.recv() {
        let own = notifier();
        // asked again every time: the user may have switched it off or on since
        let setting = own.as_ref().map_err(Clone::clone).and_then(ToastNotifier::Setting);
        let refused = match (way(setting, || in_start_menu(APP_ID)), own) {
            (Way::Quiet, _) => continue,
            (Way::Own, Ok(to)) if !job.refused => match show_own(&to, &mut job) {
                Ok(toast) => {
                    alive.push_back(toast);
                    if alive.len() > CLICKABLE {
                        alive.pop_front();
                    }
                    std::thread::sleep(Duration::from_millis(300));
                    continue;
                }
                Err(_) => true,
            },
            _ => job.refused,
        };
        if refused {
            TOLD.call_once(|| eprintln!("[hex] Windows refused a notification under Hex's own name, PowerShell shows it"));
        }
        show_fallback(job);
        std::thread::sleep(Duration::from_millis(1500));
    }
}

fn queue(job: Job) {
    static TX: OnceLock<SyncSender<Job>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = sync_channel(8);
        std::thread::spawn(move || work(&rx));
        tx
    });
    // Queue full (a big burst): drop the extra toasts, they are all in the notification centre anyway.
    let _ = tx.try_send(job);
}

pub struct WinToast;

impl Notifier for WinToast {
    fn support(&self) -> Support {
        Support::Full
    }

    fn notify(&self, title: &str, body: &str) -> Result<()> {
        queue(Job { title: clip(title, 120), body: clip(body, 240), open: None, refused: false });
        Ok(())
    }

    fn notify_open(&self, title: &str, body: &str, open: Open) -> Result<()> {
        queue(Job { title: clip(title, 120), body: clip(body, 240), open: Some(open), refused: false });
        Ok(())
    }
}

// Nothing here shows a notification.
#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{ERROR_NOT_FOUND, E_ACCESSDENIED};

    #[test]
    fn switched_off_means_quiet_and_only_a_copy_without_a_shortcut_goes_round() {
        let none = || -> bool { unreachable!("Windows knows the app: nobody looks for the shortcut") };
        assert_eq!(way(Ok(NotificationSetting::Enabled), none), Way::Own);
        for off in [
            NotificationSetting::DisabledForApplication,
            NotificationSetting::DisabledForUser,
            NotificationSetting::DisabledByGroupPolicy,
            NotificationSetting::DisabledByManifest,
        ] {
            assert_eq!(way(Ok(off), none), Way::Quiet, "{off:?}");
        }
        for e in [ERROR_NOT_FOUND.to_hresult(), E_ACCESSDENIED] {
            assert_eq!(way(Err(e.into()), || true), Way::Own, "installed, never sent one yet");
            assert_eq!(way(Err(e.into()), || false), Way::Fallback);
        }
    }

    #[test]
    fn the_app_id_is_the_one_the_installer_writes() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../../../hex-app/tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], APP_ID);
    }

    #[test]
    fn a_title_is_text_and_never_markup() {
        let _com = crate::windows::audio::Com::new();
        let x = content("<b>Tom & Jerry</b>", "\"1\" < 2").unwrap().GetXml().unwrap().to_string();
        assert!(x.contains("&lt;b&gt;Tom &amp; Jerry&lt;/b&gt;") && x.contains("&lt; 2"), "{x}");
    }

    #[test]
    fn an_id_nobody_has_is_not_in_the_start_menu() {
        let _com = crate::windows::audio::Com::new();
        assert!(!in_start_menu("local.hex.test.nobody-has-this"));
    }

    /// `cargo test -p hex-platform -- --ignored --nocapture way_here`: which way this PC would take. Only asks.
    #[test]
    #[ignore = "says something about this PC, nothing about the code"]
    fn way_here() {
        let _com = crate::windows::audio::Com::new();
        let setting = notifier().and_then(|n| n.Setting());
        println!("setting {setting:?}, shortcut {}, way {:?}", in_start_menu(APP_ID), way(setting.clone(), || in_start_menu(APP_ID)));
    }
}
