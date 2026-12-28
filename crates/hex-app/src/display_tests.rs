use super::*;
use hex_platform::fakepc::{mode, FakePc};

struct Rig {
    pc: &'static FakePc,
    c: Controller,
    dir: PathBuf,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn wired(pc: &'static FakePc, dir: &Path) -> Controller {
    let mut c = Controller::new(Pc { display: pc, audio: pc, power: pc, streaming: pc }, dir);
    c.pause = Duration::ZERO;
    c
}

fn rig(name: &str) -> Rig {
    let dir = std::env::temp_dir().join(format!("hex-display-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pc: &'static FakePc = Box::leak(Box::default());
    Rig { pc, c: wired(pc, &dir), dir }
}

impl Rig {
    fn log(&self) -> Vec<String> {
        std::mem::take(&mut self.pc.state().log)
    }
    /// Hex dies and starts again.
    fn again(&mut self) {
        self.c = wired(self.pc, &self.dir);
    }
    fn record(&self) -> bool {
        self.dir.join("display-restore.json").exists()
    }
}

fn named(id: &str) -> Option<Named> {
    Some(Named { id: id.into(), name: id.to_uppercase() })
}

const UHD120: Mode = Mode { w: 3840, h: 2160, hz: 120 };

fn all_on_tv() -> Pref {
    Pref { hdr: true, mode: Some(UHD120), mode_on: Some("tv".into()), screen: named("tv"), sound: named("tv"), plan: named("performance"), here: None }
}

const SET: [&str; 5] = ["main tv", "mode tv 3840x2160@120", "hdr tv true", "sound tv", "plan performance"];
const BACK: [&str; 5] = ["hdr tv false", "mode tv 3840x2160@60", "main desk", "sound phones", "plan balanced"];

#[test]
fn everything_is_set_and_given_back() {
    let mut r = rig("all");
    assert_eq!(r.c.begin("a", &all_on_tv()).len(), 5);
    assert_eq!(r.log(), SET);
    assert!(r.record() && !r.c.owes());
    assert!(r.c.release("other").is_empty(), "somebody else's end");
    r.c.release("a");
    assert_eq!(r.log(), BACK);
    assert!(!r.record());
}

#[test]
fn nothing_chosen_and_nothing_to_change_touch_nothing() {
    let mut r = rig("nothing");
    assert!(r.c.begin("a", &Pref::default()).is_empty());
    // already so: HDR that was on stays on afterwards
    r.pc.state().screens[0].hdr = Some(true);
    let p = Pref { hdr: true, mode: Some(Mode { w: 2560, h: 1440, hz: 165 }), sound: named("phones"), plan: named("balanced"), ..Default::default() };
    assert!(r.c.begin("a", &p).is_empty());
    r.c.release("a");
    assert!(r.log().is_empty() && !r.record());
}

#[test]
fn a_crash_of_hex_or_the_pc_is_made_good_at_the_next_start() {
    let mut r = rig("crash");
    r.c.begin("a", &all_on_tv());
    r.log();
    r.again();
    assert_eq!(r.c.games(), ["a"]);
    assert!(r.c.owes());
    r.c.settle();
    assert_eq!(r.log(), BACK);

    // after a restart of the PC the display is as it was; only what the system keeps is undone
    r.c.begin("a", &all_on_tv());
    {
        let mut s = r.pc.state();
        s.screens[0].main = true;
        s.screens[1].main = false;
        s.screens[1].mode = mode(3840, 2160, 60);
        s.log.clear();
    }
    r.again();
    r.c.settle();
    assert_eq!(r.log(), ["hdr tv false", "sound phones", "plan balanced"]);
}

#[test]
fn where_hex_is_gets_the_picture_settings_and_the_main_display_stays() {
    let mut r = rig("here");
    let p = Pref { hdr: true, here: Some("tv".into()), ..Default::default() };
    assert_eq!(r.c.begin("a", &p), ["HDR"]);
    let all = r.c.screens().unwrap();
    assert!(all.iter().any(|s| s.id == "tv" && !s.main && s.hdr == Some(true)), "{all:?}");
}

#[test]
fn a_game_that_outlived_hex_keeps_its_screen() {
    let mut r = rig("adopt");
    r.c.begin("a", &all_on_tv());
    r.again();
    r.log();
    r.c.adopt("a");
    assert!(r.c.settle().is_empty() && !r.c.owes());
    r.c.release("a");
    assert_eq!(r.log(), BACK);
}

#[test]
fn what_the_user_changes_during_the_game_stays() {
    let mut r = rig("user");
    r.c.begin("a", &all_on_tv());
    {
        let mut s = r.pc.state();
        s.screens[1].hdr = Some(false);
        s.screens[1].mode = mode(1920, 1080, 60);
        s.outputs.push(hex_platform::couch::AudioOutput { id: "bt".into(), name: "Bluetooth".into(), current: false });
        s.outputs.iter_mut().for_each(|o| o.current = o.id == "bt");
        s.log.clear();
    }
    r.c.release("a");
    assert_eq!(r.log(), ["main desk", "plan balanced"]);
    assert!(!r.record());
}

#[test]
fn a_rounded_refresh_rate_is_still_ours() {
    let mut r = rig("round");
    r.c.begin("a", &all_on_tv());
    r.pc.state().screens[1].mode.refresh_hz = 119;
    r.log();
    r.c.release("a");
    assert!(r.log().contains(&"mode tv 3840x2160@60".to_string()));
}

#[test]
fn an_unplugged_display_gets_its_hdr_back_later() {
    let mut r = rig("unplug");
    r.c.begin("a", &all_on_tv());
    let (tv, sound) = {
        let mut s = r.pc.state();
        let tv = s.screens.remove(1);
        let sound = s.outputs.remove(1);
        s.screens[0].main = true;
        s.outputs[0].current = true;
        s.log.clear();
        (tv, sound)
    };
    r.c.release("a");
    assert_eq!(r.log(), ["sound phones", "plan balanced"]);
    assert!(r.record() && r.c.owes());
    // another game may still change the rest, and its end does not lose the old line
    assert_eq!(r.c.begin("b", &Pref { hdr: true, ..Default::default() }), ["HDR"]);
    r.c.release("b");
    assert_eq!(r.log(), ["hdr desk true", "hdr desk false"]);
    assert!(r.c.owes());
    {
        let mut s = r.pc.state();
        s.screens.push(Screen2(tv).off());
        s.outputs.push(sound);
        s.outputs[1].current = false;
    }
    r.c.settle();
    assert_eq!(r.log(), ["hdr tv false"]);
    assert!(!r.record());
}

/// The display as it comes back: its old mode, not the main one, HDR still on.
struct Screen2(hex_platform::Screen);
impl Screen2 {
    fn off(mut self) -> hex_platform::Screen {
        self.0.main = false;
        self.0.mode = mode(3840, 2160, 60);
        self.0
    }
}

#[test]
fn a_line_that_never_can_be_done_is_dropped_after_a_month() {
    let mut r = rig("old");
    let old = hex_store::now_unix() - KEEP_SECS - 10;
    let rec = format!(r#"{{"games":["a"],"changes":[{{"what":"hdr","screen":"gone","from":false}}],"at":{old}}}"#);
    std::fs::write(r.dir.join("display-restore.json"), rec).unwrap();
    r.c.settle();
    assert!(!r.record() && r.log().is_empty());
}

#[test]
fn a_chosen_device_that_is_not_there_changes_nothing() {
    let mut r = rig("absent");
    let p = Pref { screen: named("beamer"), sound: named("beamer"), plan: named("turbo"), mode_on: Some("beamer".into()), ..all_on_tv() };
    assert!(r.c.begin("a", &p).is_empty());
    // a mode that was seen on another display, and one the driver does not list
    let other = Pref { mode: Some(UHD120), mode_on: Some("tv".into()), ..Default::default() };
    assert!(r.c.begin("a", &other).is_empty());
    let unknown = Pref { mode: Some(Mode { w: 5120, h: 2880, hz: 60 }), ..Default::default() };
    assert!(r.c.begin("a", &unknown).is_empty());
    assert!(r.log().is_empty() && !r.record());
}

#[test]
fn a_part_that_fails_is_not_undone_and_does_not_stop_the_rest() {
    let mut r = rig("fail");
    r.pc.state().broken = vec!["mode", "sound"];
    assert_eq!(r.c.begin("a", &all_on_tv()), ["main display", "HDR", "power plan"]);
    r.log();
    r.pc.state().broken.clear();
    r.c.release("a");
    assert_eq!(r.log(), ["hdr tv false", "main desk", "plan balanced"]);
}

#[test]
fn what_cannot_be_given_back_now_is_tried_again() {
    let mut r = rig("retry");
    r.c.begin("a", &all_on_tv());
    r.log();
    r.pc.state().broken = vec!["screens"];
    r.c.release("a");
    assert_eq!(r.log(), ["sound phones", "plan balanced"]);
    r.pc.state().broken = vec!["hdr"];
    r.c.settle();
    assert_eq!(r.log(), ["mode tv 3840x2160@60", "main desk"]);
    r.pc.state().broken.clear();
    r.c.settle();
    assert_eq!(r.log(), ["hdr tv false"]);
    assert!(!r.c.owes());
}

#[test]
fn without_a_way_back_on_disk_nothing_changes() {
    let mut r = rig("nodisk");
    // a folder where the file belongs: it cannot be written
    std::fs::create_dir_all(r.dir.join("display-restore.json").join("x")).unwrap();
    assert!(r.c.begin("a", &all_on_tv()).is_empty());
    assert!(r.c.try_mode("tv", UHD120).is_err());
    assert!(r.log().is_empty());
}

#[test]
fn two_games_at_once() {
    let mut r = rig("two");
    r.c.begin("a", &all_on_tv());
    r.log();
    assert!(r.c.begin("b", &Pref { plan: named("performance"), hdr: true, ..Default::default() }).is_empty());
    assert!(r.log().is_empty(), "the first one's stay while it runs");
    r.c.release("a");
    let its_own = ["hdr desk true", "plan performance"];
    assert_eq!(r.log(), [&BACK[..], &its_own[..]].concat(), "b runs on with its own");
    assert_eq!(r.c.games(), ["b"]);
    r.c.release("b");
    assert_eq!(r.log(), ["hdr desk false", "plan balanced"]);
    assert!(!r.record());
}

#[test]
fn a_second_game_that_wants_the_same_sees_no_change() {
    let mut r = rig("same");
    r.c.begin("a", &all_on_tv());
    r.c.begin("b", &all_on_tv());
    r.c.begin("c", &Pref { hdr: true, ..Default::default() });
    r.log();
    // the one that joined ends first: nothing of it was set
    r.c.release("c");
    r.c.release("a");
    assert!(r.log().is_empty());
    // Hex dies here: the game to look for is the one that still runs
    assert_eq!(r.c.games(), ["b"]);
    r.c.release("b");
    assert_eq!(r.log(), BACK);
}

#[test]
fn the_next_game_wants_nothing_that_is_not_so_already() {
    let mut r = rig("plain");
    r.c.begin("a", &all_on_tv());
    r.c.begin("b", &Pref { sound: named("phones"), ..Default::default() });
    r.log();
    r.c.release("a");
    assert_eq!(r.log(), BACK);
    assert!(!r.record());
    assert!(r.c.release("b").is_empty());
}

#[test]
fn one_game_right_after_the_other() {
    let mut r = rig("after");
    r.c.begin("a", &all_on_tv());
    assert!(r.c.others("b").is_empty(), "a game that still loads has not ended");
    r.c.runs("a");
    assert_eq!(r.c.others("b"), ["a"]);
    assert!(r.c.others("a").is_empty());
    r.log();
    // its processes are gone, the word about its end comes later
    r.c.gone("a");
    assert_eq!(r.log(), BACK);
    r.c.begin("b", &all_on_tv());
    assert_eq!(r.log(), SET);
    r.c.release("a");
    assert!(r.log().is_empty(), "the late word changes nothing for b");
    r.c.release("b");
    assert_eq!(r.log(), BACK);
    // the first one is started again before that word
    r.c.begin("a", &all_on_tv());
    r.c.runs("a");
    r.c.gone("a");
    r.c.begin("a", &all_on_tv());
    r.log();
    r.c.release("a");
    assert!(r.log().is_empty() && !r.c.owes(), "it was about the run before");
    r.c.release("a");
    assert_eq!(r.log(), BACK);
}

#[test]
fn the_screen_goes_back_before_the_return() {
    let mut r = rig("black");
    // not seen running, and a game without settings: nothing happens and no mark is left behind
    r.c.begin("a", &all_on_tv());
    r.log();
    assert!(!r.c.holds("a") && r.c.gone_early("a").is_empty() && r.log().is_empty());
    r.c.runs("plain");
    assert!(!r.c.holds("plain") && r.c.gone_early("plain").is_empty());
    r.c.runs("a");
    assert!(r.c.holds("a"));
    r.c.gone_early("a");
    assert_eq!(r.log(), BACK);
    // the late word, and the return that asks twice
    assert!(r.c.gone_early("a").is_empty());
    r.c.release("a");
    assert!(r.log().is_empty() && !r.c.owes());
    // its end was told first: the next run still ends with its own end
    r.c.begin("a", &all_on_tv());
    r.c.runs("a");
    r.c.release("a");
    r.log();
    assert!(r.c.gone_early("a").is_empty());
    r.c.begin("a", &all_on_tv());
    r.log();
    r.c.release("a");
    assert_eq!(r.log(), BACK);
}

#[test]
fn played_again_at_once_the_display_does_not_switch() {
    let mut r = rig("again");
    r.c.begin("a", &all_on_tv());
    r.c.runs("a");
    r.log();
    // Play before the end was told, and that word comes when the next run has begun (see `keep_display_for_next`)
    r.c.begin("a", &all_on_tv());
    assert!(!r.c.holds("a"), "the new run is not there yet");
    r.c.release("a");
    assert!(r.log().is_empty());
    r.c.runs("a");
    assert!(r.c.holds("a"));
    r.c.release("a");
    assert_eq!(r.log(), BACK);
    assert!(!r.c.owes());
}

#[test]
fn a_shutdown_that_did_not_happen() {
    let mut r = rig("stays");
    r.c.begin("a", &all_on_tv());
    r.log();
    r.c.release_all();
    assert_eq!(r.log(), BACK);
    // the game runs on and gets its screen again, and its end is still its end
    r.c.begin("a", &all_on_tv());
    r.log();
    r.c.release("a");
    assert_eq!(r.log(), BACK);
}

#[test]
fn a_headset_unplugged_while_playing() {
    let mut r = rig("phones");
    let p = Pref { sound: named("tv"), ..Default::default() };
    // the one to go back to is away when the game ends
    r.c.begin("a", &p);
    let phones = r.pc.state().outputs.remove(0);
    r.log();
    assert!(r.c.release("a").is_empty());
    assert!(r.c.owes());
    r.pc.state().outputs.push(hex_platform::couch::AudioOutput { current: false, ..phones });
    r.c.settle();
    assert_eq!(r.log(), ["sound phones"]);
    assert!(!r.record());
    // the one the game used is away: the system took any other, and would return to it later
    r.c.begin("a", &p);
    {
        let mut s = r.pc.state();
        s.outputs.retain(|o| o.id != "tv");
        s.outputs[0].current = true;
        s.log.clear();
    }
    r.c.release("a");
    assert_eq!(r.log(), ["sound phones"]);
}

#[test]
fn a_game_that_starts_itself_again_gets_its_screen_back() {
    let mut r = rig("restart");
    r.c.begin("a", &all_on_tv());
    r.c.runs("a");
    r.log();
    r.c.gone_early("a");
    assert_eq!(r.log(), BACK);
    r.c.came_back("a", &all_on_tv());
    assert_eq!(r.log(), SET);
    assert!(r.c.came_back("a", &all_on_tv()).is_empty() && r.log().is_empty(), "once");
    r.c.release("a");
    assert_eq!(r.log(), BACK, "the one word about its end is about the second part");
    assert!(!r.c.owes());
    // its end was told meanwhile: a process that comes later is another run's
    r.c.begin("a", &all_on_tv());
    r.c.runs("a");
    r.c.gone_early("a");
    r.c.release("a");
    r.log();
    assert!(r.c.came_back("a", &all_on_tv()).is_empty() && r.log().is_empty());
}

#[test]
fn a_system_that_saves_everything_gets_it_back_when_the_display_is_there_again() {
    let mut r = rig("lasting");
    r.pc.state().lasting = true;
    r.pc.state().modes.push(mode(3840, 2160, 59));
    r.pc.state().screens[1].mode = mode(3840, 2160, 59);
    r.c.begin("a", &all_on_tv());
    assert_eq!(r.log(), SET);
    // the TV is pulled out during the game: Plasma goes on with the desk, and has our settings again when the TV returns
    let tv = r.pc.state().screens.pop().unwrap();
    r.pc.state().screens[0].main = true;
    r.c.release("a");
    assert_eq!(r.log(), ["sound phones", "plan balanced"]);
    r.again();
    r.c.settle();
    assert!(r.log().is_empty() && r.c.owes());
    r.pc.state().screens[0].main = false;
    r.pc.state().screens.push(tv);
    r.c.settle();
    assert_eq!(r.log(), ["hdr tv false", "mode tv 3840x2160@59", "main desk"]);
    assert!(!r.record());
}

#[test]
fn a_snapshot_nobody_can_read_falls_back_to_the_plain_mode() {
    let mut r = rig("snap");
    r.pc.state().lasting = true;
    r.c.begin("a", &Pref { hdr: false, ..all_on_tv() });
    r.log();
    let f = r.dir.join("display-restore.json");
    let t = std::fs::read_to_string(&f).unwrap();
    assert!(t.contains("tv 3840 2160 60"));
    std::fs::write(&f, t.replace("tv 3840 2160 60", "tv x")).unwrap();
    r.c.release("a");
    assert_eq!(r.log()[0], "mode tv 3840x2160@60");
}

#[test]
fn a_quick_second_start_survives_the_late_end_of_the_first() {
    let mut r = rig("quick");
    r.c.begin("a", &all_on_tv());
    r.c.begin("a", &all_on_tv());
    r.log();
    r.c.release("a");
    assert!(r.log().is_empty());
    r.c.release("a");
    assert_eq!(r.log(), BACK);
}

#[test]
fn hands_off_while_streaming() {
    let mut r = rig("stream");
    r.pc.state().streaming = true;
    assert!(r.c.begin("a", &all_on_tv()).is_empty());
    assert_eq!(r.c.try_mode("tv", UHD120), Err("streaming"));
    r.pc.state().streaming = false;
    r.c.begin("a", &all_on_tv());
    r.log();
    // a stream that began during the game: given back once it is over
    r.pc.state().streaming = true;
    r.c.release("a");
    assert!(r.log().is_empty() && r.c.owes());
    r.pc.state().streaming = false;
    r.c.settle();
    assert_eq!(r.log(), BACK);
}

#[test]
fn a_new_mode_is_tried_first_and_goes_back_by_itself() {
    let mut r = rig("try");
    let want = Pref { mode: Some(UHD120), screen: named("tv"), ..Default::default() };
    assert_eq!(r.c.checked(want.clone(), []), None, "never seen");
    r.c.try_mode("tv", UHD120).unwrap();
    assert_eq!(r.log(), ["mode tv 3840x2160@120"]);
    assert!(r.c.trial_left().unwrap() <= TRY_FOR && r.record());
    // nobody answered
    assert!(!r.c.end_trial(false));
    assert_eq!(r.log(), ["mode tv 3840x2160@60"]);
    assert_eq!(r.c.checked(want.clone(), []), None);
    // an answer after the time is none
    r.c.try_mode("tv", UHD120).unwrap();
    r.c.trial.as_mut().unwrap().0 = Instant::now() - Duration::from_secs(1);
    assert!(!r.c.end_trial(true));
    r.c.try_mode("tv", UHD120).unwrap();
    assert!(r.c.end_trial(true));
    assert!(!r.record());
    let ok = r.c.checked(want.clone(), []).unwrap();
    assert_eq!(ok.mode_on.as_deref(), Some("tv"));
    // the main display is another one
    assert_eq!(r.c.checked(Pref { screen: None, ..want.clone() }, []), None);
    // saved before: may be saved again, also while the display is away
    r.again();
    r.pc.state().screens.pop();
    assert_eq!(r.c.checked(Pref { hdr: true, ..ok.clone() }, [&ok]).unwrap().mode_on.as_deref(), Some("tv"));
    assert_eq!(r.c.try_mode("tv", UHD120), Err("gone"));
}

#[test]
fn a_mode_seen_for_one_game_is_seen_for_all() {
    let r = rig("others");
    let known = Pref { mode: Some(UHD120), mode_on: Some("tv".into()), screen: named("tv"), ..Default::default() };
    let on = |new: Pref, known: &[&Pref]| r.c.checked(new, known.iter().copied()).map(|p| p.mode_on);
    let taken = Pref { mode_on: None, ..known.clone() };
    assert_eq!(on(taken.clone(), &[&known]), Some(Some("tv".into())));
    // "the main one" is another display, where nobody saw it
    assert_eq!(on(Pref { screen: None, ..taken.clone() }, &[&known]), None);
    r.pc.state().screens.iter_mut().for_each(|s| s.main = s.id == "tv");
    assert_eq!(on(Pref { screen: None, ..taken.clone() }, &[&known]), Some(Some("tv".into())));
    assert_eq!(on(Pref { mode: Some(Mode { hz: 100, ..UHD120 }), ..taken }, &[&known]), None);
}

#[test]
fn a_trial_ends_with_hex_and_before_a_game() {
    let mut r = rig("trialend");
    r.c.try_mode("tv", UHD120).unwrap();
    r.again();
    r.log();
    r.c.settle();
    assert_eq!(r.log(), ["mode tv 3840x2160@60"]);
    r.c.try_mode("tv", UHD120).unwrap();
    r.c.begin("a", &Pref { plan: named("performance"), ..Default::default() });
    assert_eq!(r.log(), ["mode tv 3840x2160@120", "mode tv 3840x2160@60", "plan performance"]);
    assert_eq!(r.c.try_mode("tv", UHD120), Err("busy"), "a game holds the screen");
    r.c.release_all();
    assert_eq!(r.log(), ["plan balanced"]);
}

#[test]
fn the_record_of_an_older_version() {
    let mut r = rig("legacy");
    std::fs::write(r.dir.join("display-restore.json"), r#"{"game":"steam:1","hdr":false,"mode":{"w":2560,"h":1440,"hz":165}}"#).unwrap();
    r.pc.state().screens[0].hdr = Some(true);
    r.c.settle();
    assert_eq!(r.log(), ["hdr desk false"]);
    assert!(!r.record());
}

#[test]
fn a_damaged_record_is_no_reason_to_stop() {
    let mut r = rig("damaged");
    std::fs::write(r.dir.join("display-restore.json"), "{\"games\":").unwrap();
    assert!(r.c.settle().is_empty());
    assert_eq!(r.c.begin("a", &all_on_tv()).len(), 5);
}

#[test]
fn modes_worth_showing() {
    let now = Mode { w: 2560, h: 1440, hz: 165 };
    let all = vec![
        mode(640, 480, 60),
        mode(2560, 1440, 59),
        mode(2560, 1440, 60),
        mode(2560, 1440, 165),
        mode(1920, 1080, 24),
        mode(1920, 1080, 60),
        mode(1920, 1080, 75),
        mode(1920, 1080, 120),
        mode(1920, 1080, 144),
    ];
    let v: Vec<_> = worth_showing(all, now).into_iter().map(|m| (m.h, m.hz)).collect();
    assert_eq!(v, [(1440, 165), (1440, 60), (1080, 144), (1080, 120), (1080, 75)]);
}

#[test]
fn preferences_are_kept_and_checked() {
    let r = rig("prefs");
    std::fs::write(r.dir.join("display-prefs.json"), r#"{"games":{"steam:1":{"hdr":true,"mode":{"w":1920,"h":1080,"hz":60}}}}"#).unwrap();
    let p = Prefs::open(&r.dir);
    assert_eq!(p.get("steam:1").unwrap().mode, Some(Mode { w: 1920, h: 1080, hz: 60 }));
    p.set("steam:2", Some(all_on_tv())).unwrap();
    assert_eq!(Prefs::open(&r.dir).get("steam:2"), Some(all_on_tv()));
    assert!(p.set("steam:3", Some(Pref { mode: Some(Mode { w: 1, h: 1, hz: 1 }), ..Default::default() })).is_err());
    assert!(p.set("steam:3", Some(Pref { sound: named(&"x".repeat(500)), ..Default::default() })).is_err());
    assert!(p.set("", Some(all_on_tv())).is_err());
    p.set("steam:2", Some(Pref::default())).unwrap();
    assert_eq!(p.all().len(), 1);
    p.replace([("a".to_string(), Pref { sound: named(""), ..Default::default() }), ("b".to_string(), all_on_tv())].into()).unwrap();
    assert_eq!(p.all().keys().collect::<Vec<_>>(), ["b"]);
}
