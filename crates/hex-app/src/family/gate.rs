//! Which commands of the page answer while a profile is locked or a child plays. Everything not named here is refused, so a new command
//! is closed until somebody decides (a test asks for that decision).

use serde_json::Value;
use std::collections::HashSet;

/// What a command is asked about, so that the answer can depend on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arg {
    Free,
    /// `id` is a game.
    Game,
    /// `ids` are games.
    Games,
    /// `group` is a tile of a third-party launcher group.
    Group,
    /// A settings patch: only [`LOOKS`].
    Settings,
}

/// While the PIN is not given: the window, the lock screen itself, and a game that still runs.
pub const LOCKED: &[&str] = &[
    "platform_capabilities",
    "get_settings",
    "get_environment",
    "window_minimize",
    "window_toggle_maximize",
    "window_close",
    "window_is_maximized",
    "window_set_fullscreen",
    "get_launch_mode",
    "profiles_list",
    "profile_switch",
    "family_state",
    "family_unlock",
    "quit_app",
    "couch_status",
    "couch_volume",
    "couch_output",
    "couch_power",
    "couch_later",
    "couch_timer",
    "haptic",
    "haptic_status",
    "mac_pads",
    "pad_is_ours",
    "pad_touched",
    "stage_end",
    "ui_log",
    // who cannot see the lock screen has to hear it
    "screen_reader",
    "speak_aloud",
];

/// What a child profile may do besides [`LOCKED`].
pub const CHILD: &[(&str, Arg)] = &[
    ("family_more", Arg::Free),
    // the question to a parent, and its answer with the PIN: they name a game that is not allowed
    ("family_ask", Arg::Free),
    ("family_ask_end", Arg::Free),
    ("family_allow", Arg::Free),
    ("family_lock", Arg::Free),
    ("get_library", Arg::Free),
    ("refresh", Arg::Free),
    ("library_heard", Arg::Free),
    ("play", Arg::Game),
    ("game_end_now", Arg::Game),
    ("launch_give_up", Arg::Game),
    ("play_direct", Arg::Game),
    ("xbox_trouble", Arg::Game),
    ("third_party_groups", Arg::Free),
    ("third_party_play", Arg::Group),
    // without the licence of an itch.io game it cannot start
    ("itch_licence", Arg::Game),
    ("itch_licence_answer", Arg::Game),
    ("quit_game", Arg::Game),
    ("game_process_count", Arg::Game),
    ("game_window", Arg::Game),
    ("game_return", Arg::Game),
    ("stage_begin", Arg::Game),
    ("stage_handoff", Arg::Free),
    ("stage_show", Arg::Free),
    ("prompts_view", Arg::Free),
    ("prompt_show", Arg::Free),
    ("prompt_dismiss", Arg::Free),
    ("update_view", Arg::Free),
    ("update_answer", Arg::Free),
    ("set_favorite", Arg::Game),
    ("set_hidden", Arg::Game),
    ("set_status", Arg::Game),
    ("set_play_next", Arg::Game),
    ("set_rating", Arg::Game),
    ("game_note", Arg::Game),
    ("set_game_note", Arg::Game),
    ("game_copies", Arg::Game),
    ("create_collection", Arg::Free),
    ("delete_collection", Arg::Free),
    ("set_in_collection", Arg::Game),
    ("save_smart_collection", Arg::Free),
    ("delete_smart_collection", Arg::Free),
    ("update_games", Arg::Games),
    ("undo_update_games", Arg::Free),
    ("library_genres", Arg::Free),
    ("library_good_for", Arg::Free),
    ("network_gone", Arg::Free),
    ("library_platforms", Arg::Free),
    ("warm_genres", Arg::Free),
    ("get_game_details", Arg::Game),
    ("get_trophies", Arg::Game),
    ("get_trophy_pins", Arg::Game),
    ("set_trophy_pins", Arg::Game),
    ("show_trophy", Arg::Game),
    ("get_stats", Arg::Free),
    ("play_history", Arg::Free),
    ("game_sessions", Arg::Game),
    // shorter or longer play time only with a parent's PIN
    ("session_fix", Arg::Game),
    ("games_running", Arg::Free),
    ("game_updated_since", Arg::Game),
    ("year_review", Arg::Free),
    ("suggest_games", Arg::Free),
    ("suggest_refuse", Arg::Game),
    ("suggest_reset", Arg::Free),
    ("set_settings", Arg::Settings),
    ("notes_list", Arg::Free),
    ("notes_read", Arg::Free),
    ("notes_clear", Arg::Free),
    ("get_data_notices", Arg::Free),
    // only pictures of the child's own games are in the answer (media/sight.rs)
    ("media_list", Arg::Free),
    ("media_game", Arg::Game),
    ("media_seen", Arg::Free),
    ("media_favourite", Arg::Free),
    ("media_poster", Arg::Free),
    ("enter_big_screen_cmd", Arg::Free),
    ("pad_mouse_view", Arg::Free),
];

/// Settings a child may change: how Hex looks and feels, never what it may do.
pub const LOOKS: &[&str] = &[
    "view",
    "segment",
    "sort",
    "launcher",
    "coverSize",
    "showHidden",
    "reduceMotion",
    "language",
    "uiScale",
    "screenEdges",
    "textSize",
    "contrast",
    "readAloud",
    "theme",
    "accent",
    "vibration",
    "uiSounds",
    "lightBar",
    "padConfirm",
    "padDeadZone",
    "homeRows",
    "homePins",
    "bigScreen",
    "startFullscreen",
    "idleScreen",
    "idleFavs",
];

/// Refusals the page has words for.
pub const NO_LOCKED: &str = "family:locked";
pub const NO_CHILD: &str = "family:child";
pub const NO_GAME: &str = "family:game";

pub fn locked(cmd: &str) -> Result<(), &'static str> {
    LOCKED.contains(&cmd).then_some(()).ok_or(NO_LOCKED)
}

pub fn child(cmd: &str, args: &Value, games: &HashSet<String>) -> Result<(), &'static str> {
    if LOCKED.contains(&cmd) {
        return Ok(());
    }
    let (_, arg) = CHILD.iter().find(|(c, _)| *c == cmd).ok_or(NO_CHILD)?;
    let known = |v: &Value| v.as_str().is_some_and(|id| games.contains(id));
    let ok = match arg {
        Arg::Free => true,
        Arg::Game => known(&args["id"]),
        Arg::Games => args["ids"].as_array().is_some_and(|a| a.iter().all(known)),
        Arg::Group => args["group"].as_str().is_some_and(|g| games.contains(&hex_core::Source::Thirdparty.make_id(g))),
        Arg::Settings => return args["settings"].as_object().is_some_and(|o| o.keys().all(|k| LOOKS.contains(&k.as_str()))).then_some(()).ok_or(NO_CHILD),
    };
    ok.then_some(()).ok_or(NO_GAME)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Refused in a child profile, each on purpose. A command that is in none of the lists fails the test below.
    const CLOSED: &[&str] = &[
        // the way out: other people's profiles and the rules themselves
        "profile_create",
        "profile_delete",
        "profile_rename",
        "family_pin_set",
        "family_pin_asks",
        "family_parent",
        "family_parent_end",
        "family_hidden",
        "family_child_new",
        "family_child_set",
        "family_child_end",
        "family_ages",
        "family_week",
        // the store
        "shop_home",
        "shop_search",
        "shop_title_art",
        "shop_art_search",
        "shop_page",
        "shop_wishlist_add",
        "shop_wishlist_remove",
        "shop_wishlist_import_steam",
        "shop_get_settings",
        "shop_set_settings",
        "shop_open_external",
        "redeem_open",
        "shop_mark_seen",
        "shop_catalog",
        "shop_catalog_meta",
        "shop_front",
        "shop_related",
        "shop_rates",
        "shop_ignore",
        "shop_wishlist_target",
        "shop_recent",
        "shop_wishlist_import_profile",
        "shop_catalog_extra",
        "shop_sales",
        "shop_refresh",
        "shop_hardware",
        "shop_wont_run",
        // people
        "friends_get",
        "friends_count",
        "friends_get_config",
        "friends_set_config",
        "friends_link",
        "friends_unlink",
        "friends_open",
        "friends_xbox_sign_in",
        "friends_xbox_cancel",
        "friends_xbox_sign_out",
        "social_games",
        "social_check",
        "social_session",
        "social_join",
        "social_mute",
        "social_set",
        "get_game_reviews",
        // accounts
        "get_accounts",
        "sign_in",
        "cancel_sign_in",
        "sign_out",
        "sync_account",
        "open_store_download",
        "open_gaming_services",
        "launcher_setup_info",
        "launcher_setup_view",
        "launcher_setup_start",
        "launcher_setup_open",
        "launcher_setup_cancel",
        "steam_accounts",
        "steam_game_owner",
        "steam_switch",
        "steam_forget",
        "steam_entry_status",
        "steam_entry_set",
        "steam_shelves_preview",
        "steam_shelves_take",
        "steam_shelves_undo",
        "signin_share_status",
        "signin_share_enable",
        "signin_share_folder",
        "signin_share_find",
        "signin_share_ask",
        "signin_share_cancel",
        "signin_share_give",
        "signin_share_ignore",
        "signin_share_unlink",
        "signin_share_skip",
        "get_extras_settings",
        "set_extras_settings",
        // how games run: numbers for a grown-up
        "frames_view",
        "frames_set",
        "frames_last",
        "frames_allow",
        // the key of a person
        "retro_account",
        "set_retro_account",
        // add-ons and assistants
        "addons_list",
        "addons_install",
        "addons_pick",
        "addons_remove",
        "addons_set_enabled",
        "addons_set_permission",
        "addons_grant_all",
        "addons_entry",
        "addons_call",
        "addons_sanitize",
        "addons_launch",
        "addons_set_setting",
        "addons_themes",
        "addons_active_theme",
        "addons_set_theme",
        "addons_strike",
        "addons_open_folder",
        "addons_add_exe_root",
        "addons_remove_exe_root",
        "addons_providers",
        "addons_set_override",
        "addons_clear_override",
        "addons_route",
        "addons_provider_failed",
        "addons_provider_ok",
        "addons_provider_sanitize",
        "addons_sanitize_rich",
        "addons_tasks_due",
        "addons_warnings",
        "addons_wallpaper_apply",
        "addons_update",
        "addons_broken",
        "addons_event",
        "addons_store_answer",
        "addons_drives",
        "addons_dev_get",
        "addons_dev_set",
        "addons_dev_link",
        "addons_dev_create",
        "addons_dev_reload",
        "addons_dev_poll",
        "addons_dev_check",
        "addons_dev_pack",
        "addons_dev_log",
        "addons_dev_log_clear",
        "addons_dev_note",
        "addons_updates",
        "addons_look",
        "addons_set_looks",
        "addons_update_result",
        "addons_catalog",
        "addons_catalog_open",
        "addons_catalog_install",
        "addons_dev_key",
        "addons_dev_key_create",
        // parents choose what lies on the desktop
        "shortcut_make",
        "phone_status",
        "phone_set_enabled",
        "phone_code",
        "phone_here",
        "phone_remove",
        // who may answer a child is not for the child to say
        "phone_answers",
        "phone_report",
        "phone_network_settings",
        "mcp_get",
        "mcp_set_enabled",
        "mcp_revoke",
        "mcp_forget_clients",
        "mcp_audit",
        "mcp_audit_clear",
        "mcp_answer",
        // installs, removals, other programs and folders
        "install",
        "open_launcher",
        "open_folder",
        "third_party_open",
        "open_external",
        "itch_games",
        "downloads_view",
        "downloads_stores",
        "downloads_plan",
        "downloads_request",
        "downloads_update_all",
        "downloads_clear",
        "get_store_size",
        "proton_info",
        "proton_set",
        "proton_open",
        "overlay_info",
        "overlay_set",
        // a grown-up sets them, for a child as well
        "ingame_view",
        "ingame_set",
        "ingame_game",
        "ingame_game_set",
        "discord_view",
        "discord_page",
        "discord_link",
        "discord_cancel",
        "discord_unlink",
        "get_launch_options",
        "set_launch_options",
        "mods_info",
        "mods_choose",
        "mods_open",
        "mods_seen",
        "mods_names",
        "game_verify",
        "game_uninstall",
        "steam_properties",
        "storage_overview",
        "storage_measure",
        "storage_cancel",
        "storage_remove",
        "storage_room",
        "add_custom_game",
        "preview_custom_game",
        "pick_game_file",
        "path_list",
        "path_picked",
        "update_custom_game",
        "remove_custom_game",
        "get_custom_info",
        "art_candidates",
        "set_art_link",
        "set_user_title",
        "pick_user_art",
        "set_user_art_from_steam",
        "reset_user_edit",
        "folder_list",
        "folder_forget",
        "folder_pick",
        "folder_scan_start",
        "folder_scan_state",
        "folder_scan_cancel",
        "folder_scan_edit",
        "folder_scan_add",
        "folder_scan_undo",
        "set_preferred_copy",
        "separate_copy",
        "join_games",
        // games of another PC, and this one's for others
        "stream_view",
        "stream_start",
        "cloud_start",
        // a page of the system, behind which all its other settings are
        "bluetooth_open",
        "autostart_open",
        "stream_open",
        "stream_site",
        "stream_set_mac",
        "stream_reach",
        "stream_wake",
        "stream_wake_stop",
        "stream_host_games",
        "stream_tell",
        // files and settings of the whole program
        "emulators_info",
        "pad_mouse_ask",
        "get_components",
        "install_component",
        "remove_component",
        "cancel_component",
        "detect_launchers",
        "detection_report",
        "detect_playnite",
        "import_playnite",
        "start_preparation",
        "cache_info",
        "clear_cache",
        "export_diagnostics",
        "bug_report_preview",
        "send_bug_report",
        "backup_create",
        "backup_list",
        "backup_open_folder",
        "backup_preview",
        "backup_restore",
        "sync_status",
        "sync_choose",
        "sync_enable",
        "sync_now",
        "sync_backups",
        "sync_protect",
        "sync_unlock",
        "sync_unprotect",
        "list_wallpapers",
        "open_wallpapers_folder",
        "full_screen_displays",
        "display_info",
        "display_set_pref",
        "display_try",
        "display_try_end",
        "vibepollo_status",
        "vibepollo_add",
        "vibepollo_remove",
        "saves_info",
        "saves_backup",
        "saves_restore",
        "saves_delete",
        "saves_set",
        "saves_settings",
        "saves_place",
        "saves_open_backups",
        "saves_pick_folder",
        "saves_ready",
        "saves_choose",
        "saves_skip",
        // lists over everything on the computer or in the accounts
        "media_reveal",
        "media_copy",
        "media_delete",
        "media_send",
        "media_trim_info",
        "media_trim",
        "media_set_backdrop",
        "media_set_wallpaper",
        "trophies_overview",
        "year_trophies",
        "year_picture_save",
        "year_picture_show",
        "year_picture_copy",
        "year_picture_can_copy",
        "get_game_news",
        "get_game_post",
        // guides lead to the open web
        "help_places",
        "help_open",
        "get_pcgw",
        "get_hltb",
        "library_hltb",
    ];

    /// Names in `generate_handler!`, read from the source.
    fn commands() -> Vec<String> {
        let src = include_str!("../main.rs");
        let list = src.split("generate_handler![").nth(1).unwrap().split(']').next().unwrap();
        list.split(',').filter_map(|p| p.trim().rsplit("::").next().filter(|n| !n.is_empty()).map(str::to_string)).collect()
    }

    fn games() -> HashSet<String> {
        ["steam:1", "thirdparty:minecraft"].map(String::from).into()
    }

    #[test]
    fn every_command_was_decided_about_once() {
        let all = commands();
        assert!(all.len() > 250, "{}", all.len());
        for c in &all {
            let n = usize::from(LOCKED.contains(&c.as_str())) + CHILD.iter().filter(|(x, _)| x == c).count() + usize::from(CLOSED.contains(&c.as_str()));
            assert_eq!(n, 1, "`{c}`: put it in exactly one of LOCKED, CHILD and (test) CLOSED of family/gate.rs");
        }
        for c in LOCKED.iter().chain(CHILD.iter().map(|(c, _)| c)).chain(CLOSED) {
            assert!(all.iter().any(|a| a == c), "`{c}` is no command");
        }
    }

    /// The page is designed and checked against a mock that must refuse the same.
    #[test]
    fn the_mock_refuses_the_same() {
        let src = include_str!("../../ui/mockfamily.js");
        let list = src.split("CHILD_MAY = [").nth(1).unwrap().split(']').next().unwrap();
        let mock: std::collections::BTreeSet<&str> = list.split(',').map(|s| s.trim().trim_matches('\'')).filter(|s| !s.is_empty()).collect();
        let ours: std::collections::BTreeSet<&str> = LOCKED.iter().copied().chain(CHILD.iter().map(|(c, _)| *c)).collect();
        assert_eq!(mock, ours);
    }

    #[test]
    fn whatever_a_child_asks_about_another_game_is_refused() {
        let all = json!({ "id": "steam:2", "ids": ["steam:1", "steam:2"], "group": "roblox", "launcher": "x", "settings": { "tray": true } });
        let own = json!({ "id": "steam:1", "ids": ["steam:1"], "group": "minecraft", "launcher": "x", "settings": { "theme": "black" } });
        for c in commands() {
            let want = CHILD.iter().find(|(x, _)| *x == c).map(|(_, a)| *a);
            if CLOSED.contains(&c.as_str()) {
                assert_eq!(child(&c, &own, &games()), Err(NO_CHILD), "{c}");
            } else if want.is_some_and(|a| a != Arg::Free) {
                assert!(child(&c, &all, &games()).is_err(), "{c}");
                assert!(child(&c, &json!({}), &games()).is_err(), "{c} without the argument");
                assert_eq!(child(&c, &own, &games()), Ok(()), "{c}");
            }
        }
        for v in [json!({ "id": ["steam:1"] }), json!({ "id": null }), json!(null), json!({ "gameId": "steam:1" })] {
            assert_eq!(child("play", &v, &games()), Err(NO_GAME), "{v}");
        }
    }

    #[test]
    fn a_child_changes_only_how_it_looks() {
        for k in [
            "setupDone",
            "disabledLaunchers",
            "disabledSources",
            "tray",
            "startMinimized",
            "autostart",
            "wallpaper",
            "downloadArt",
            "rescanOnStart",
            "bigScreenOnPad",
            "padMouse",
            "padMouseSpeed",
            "new",
        ] {
            assert!(child("set_settings", &json!({ "settings": { "theme": "black", k: true } }), &games()).is_err(), "{k}");
        }
    }

    #[test]
    fn a_locked_profile_answers_with_nothing_of_its_own() {
        for c in commands() {
            assert_eq!(locked(&c).is_ok(), LOCKED.contains(&c.as_str()), "{c}");
        }
        for c in ["get_library", "play", "get_stats", "notes_list", "family_hidden", "set_settings", "addons_list", "mcp_get", "refresh"] {
            assert_eq!(locked(c), Err(NO_LOCKED), "{c}");
        }
    }
}
