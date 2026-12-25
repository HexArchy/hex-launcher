//! The threads that answer the page. `#[tauri::command(async)]` runs on them, also where it waits for the disk, a store's client that starts
//! (Play: 20 s) or a site. A plain `#[tauri::command] fn` runs on the thread of the window: whatever it waits for, the window does not move.

/// Never fewer than this. Tauri takes one per processor: on a computer with two or four a start and a few pictures from the network at the same time
/// held up every other answer. An idle one costs nothing but a little address space.
const LEAST: usize = 8;

fn build(processors: usize) -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread().worker_threads(processors.max(LEAST)).thread_name("hex-answer").enable_all().build()
}

/// Before anything of Tauri runs. Without it Tauri makes its own.
pub fn start() {
    static OURS: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    let processors = std::thread::available_parallelism().map_or(1, |n| n.get());
    if processors >= LEAST {
        return;
    }
    if let Ok(r) = build(processors) {
        tauri::async_runtime::set(OURS.get_or_init(|| r).handle().clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    /// Whether a question is answered within `patience` while `busy` others block their threads. They block until it is known.
    fn answers(r: &tokio::runtime::Runtime, busy: usize, patience: Duration) -> bool {
        let (up, blocked) = channel();
        let gates: Vec<_> = (0..busy)
            .map(|_| {
                let ((open, gate), up) = (channel::<()>(), up.clone());
                r.spawn(async move {
                    let _ = up.send(());
                    let _ = gate.recv();
                });
                open
            })
            .collect();
        for _ in 0..busy.min(r.metrics().num_workers()) {
            blocked.recv().unwrap();
        }
        let (tx, rx) = channel();
        r.spawn(async move { tx.send(()) });
        let yes = rx.recv_timeout(patience).is_ok();
        drop(gates);
        // and once they are through everybody is
        assert!(yes || rx.recv_timeout(Duration::from_secs(60)).is_ok());
        yes
    }

    #[test]
    fn a_small_computer_answers_while_a_few_commands_wait() {
        let r = build(2).unwrap();
        assert_eq!(r.metrics().num_workers(), LEAST);
        assert!(answers(&r, LEAST - 2, Duration::from_secs(60)));
        r.shutdown_background();
        // what Tauri makes by itself there
        let r = tokio::runtime::Builder::new_multi_thread().worker_threads(2).build().unwrap();
        assert!(!answers(&r, LEAST - 2, Duration::from_millis(200)), "the reason for this file is gone");
        r.shutdown_background();
        assert_eq!(build(24).unwrap().metrics().num_workers(), 24);
    }

    fn sources(dir: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                sources(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n"));
            }
        }
    }

    /// Commands that may run on the thread of the window: they answer from memory, or have to do with the window itself.
    /// Those of the add-ons are here for their order: the page does not wait for one before the next.
    const ON_THE_WINDOW: &[&str] = &[
        "addons_dev_log_clear",
        "addons_dev_note",
        "addons_provider_ok",
        "cancel_sign_in",
        "friends_xbox_cancel",
        "haptic",
        "launch_give_up",
        "mcp_answer",
        "mcp_get",
        "network_gone",
        "path_picked",
        "phone_report",
        "stage_begin",
        "stage_end",
        "stage_handoff",
        "start_preparation",
        "stream_wake_stop",
        "ui_log",
        "update_answer",
        "warm_genres",
        "window_close",
        "window_is_maximized",
        "window_minimize",
        "window_toggle_maximize",
        "year_picture_can_copy",
    ];

    #[test]
    fn nothing_that_waits_runs_on_the_thread_of_the_window() {
        let mut files = Vec::new();
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let mut found = Vec::new();
        for f in &files {
            for part in f.split("#[tauri::command]\n").skip(1) {
                let line = part.lines().find(|l| !l.starts_with("#[") && !l.starts_with("//")).unwrap_or_default();
                if let Some(name) = line.split_once("async fn ").is_none().then(|| line.split_once("fn ")).flatten() {
                    found.push(name.1.split(['(', '<']).next().unwrap_or_default().to_string());
                }
            }
        }
        found.sort();
        assert_eq!(
            found, ON_THE_WINDOW,
            "a command that reads or writes a file, asks a lock that others hold for long, or the system: #[tauri::command(async)]"
        );
    }
}
