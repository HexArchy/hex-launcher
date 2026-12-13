//! A Windows toast through PowerShell (moved from hex-app's `notify::windows_toast`; no extra dependency, no registration needed:
//! it uses PowerShell's own app id). Text goes through environment variables, never into the script, so it cannot inject anything.

use crate::caps::{Notifier, Support};
use crate::error::Result;
use std::os::windows::process::CommandExt;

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

pub struct WinToast;

impl Notifier for WinToast {
    fn support(&self) -> Support {
        Support::Full
    }

    fn notify(&self, title: &str, body: &str) -> Result<()> {
        let (title, body) = (clip(title, 120), clip(body, 240));
        // One worker, one toast at a time with a gap, so a burst never spawns a pile of PowerShell processes.
        static TX: std::sync::OnceLock<std::sync::mpsc::SyncSender<(String, String)>> = std::sync::OnceLock::new();
        let tx = TX.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::sync_channel::<(String, String)>(8);
            std::thread::spawn(move || {
                while let Ok((title, body)) = rx.recv() {
                    let _ = std::process::Command::new(super::sysdir::powershell())
                        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", SCRIPT])
                        .env("HEX_TOAST_TITLE", title)
                        .env("HEX_TOAST_BODY", body)
                        .creation_flags(0x0800_0000)
                        .output();
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                }
            });
            tx
        });
        // Queue full (a big burst): drop the extra toasts, they are all in the notification centre anyway.
        let _ = tx.try_send((title, body));
        Ok(())
    }
}
