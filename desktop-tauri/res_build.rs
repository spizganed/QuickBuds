// Shares the phone app's resources instead of copying them:
// - icons: Android vector drawables -> SVG strings (`icons.rs`)
// - strings: `values*/strings.xml` for the keys below -> one table per locale (`strings.rs`)
// - Windows: the launcher icon as the exe's icon resource (Explorer, taskbar, Alt+Tab)

use std::{env, fmt::Write, fs, path::Path};

const RES: &str = "../app/src/main/res";

const ICONS: &[&str] = &[
    "ic_bud_left", "ic_bud_right", "ic_case", "ic_earbud", "ic_low_latency",
    "ic_mode_off", "ic_mode_anc_medium", "ic_mode_adaptive", "ic_mode_transparency",
    "ic_mode_anc_low", "ic_mode_anc_high", "ic_mode_anc_smart",
    "ic_layout", "ic_equalizer", "ic_gesture", "ic_hearing", "ic_devices", "ic_settings_cog", "ic_dev_tools",
    "ic_chevron_right", "ic_anc", "ic_plus", "ic_volume", "ic_power", "ic_transparency", "ic_info", "ic_find_buds", "ic_volume_off",
    "ic_tap_single", "ic_tap_double", "ic_tap_triple", "ic_hold", "ic_update", "ic_hires", "ic_spatial", "ic_language", "ic_palette",
    "ic_pencil", "ic_copy", "ic_delete", "ic_warning", "ic_chevron_down", "ic_battery", "ic_eye", "ic_eye_off", "ic_check",
    "ic_github", "ic_kofi", "ic_chat", "ic_launcher_foreground",
];

const STRINGS: &[&str] = &[
    "settings_title", "theme_title", "theme_builtin", "theme_auto", "theme_auto_sub", "theme_oled_black", "theme_classic_dark", "theme_white",
    "glass_bg_midnight", "glass_bg_aurora", "glass_bg_sunset", "glass_bg_ocean", "glass_bg_accent", "glass_bg_none",
    "theme_accent", "theme_custom", "theme_new", "theme_new_sub", "theme_new_sub_one", "theme_new_full", "theme_footer",
    "theme_new_name", "theme_copy_name", "theme_edit", "preset_title", "preset_name", "preset_preview", "preset_colors",
    "preset_duplicate", "preset_delete", "preset_delete_title", "preset_delete_active", "token_background", "token_card",
    "token_accent", "token_text", "token_text_secondary", "token_outline", "contrast_warning", "preset_hue",
    "preset_saturation", "preset_brightness", "preset_recent", "preset_hex",
    "desktop_nav_overview", "desktop_nav_app_settings", "action_dev_tools", "settings_language_title", "settings_language_sub", "language_system",
    "row_hires_title", "row_hires_sub", "row_hires_sub_pc", "row_hires_sub_off", "row_hires_sub_codec", "row_spatial_title", "row_spatial_sub", "spatial_fixed", "spatial_head_tracking", "codec_dialog_title", "codec_dialog_accept",
    "codec_msg_reconnect", "codec_msg_hires_drops_spatial", "codec_msg_spatial_drops_hires",
    "settings_issues_title", "settings_issues_sub", "issues_none", "issue_spatial_silent_title", "issue_spatial_silent_body",
    "issue_hires_spatial_title", "issue_hires_spatial_body", "issue_hires_no_codec_title", "issue_hires_no_codec_body", "about_discord_desc", "reply_title",
    "app_name", "about_version", "about_tagline", "about_github", "about_kofi", "about_discord", "about_license_title", "about_license_body",
    "settings_about_title", "settings_about_sub", "settings_appearance", "settings_general", "settings_app", "theme_accent_sub",
    "panel_corner_title", "panel_corner_sub", "panel_corner_auto", "panel_corner_tl", "panel_corner_tr", "panel_corner_bl", "panel_corner_br",
    "problem_title", "problem_sub", "problem_intro", "problem_model", "problem_category", "problem_description", "problem_description_hint", "problem_log_title", "problem_preview", "problem_send", "problem_sending", "problem_unsupported", "problem_supported_list", "problem_log_empty", "problem_cat_ui", "problem_cat_lag", "problem_cat_connection", "problem_cat_feature", "problem_cat_battery", "problem_cat_other", "crash_title",
    "report_title", "test_title", "test_sub", "test_ask_body", "test_ask_later", "test_intro", "test_start", "test_restart",
    "test_reconnecting", "test_failed", "test_section_check", "test_check_battery", "test_check_features", "test_check_states",
    "test_answered", "test_no_answer", "test_section_features", "test_works", "test_broken", "test_skip", "test_skipped",
    "test_not_marked", "test_broken_hint", "test_mark_all",
    "update_title", "update_installed", "update_latest", "update_check", "update_checking", "update_up_to_date",
    "support_kofi_title", "support_kofi_body", "support_kofi_action", "support_github_title", "support_github_body", "support_github_action", "support_later", "support_never",
    "update_available", "update_install", "update_failed", "update_auto_title", "update_beta_title", "update_beta_sub", "update_auto_sub", "settings_clear_battery_title",
    "settings_clear_battery_sub", "update_found_title",
    "settings_layout_title", "settings_layout_sub", "settings_haptics_title", "settings_haptics_sub", "settings_anc_pick_title", "settings_anc_pick_sub",
    "settings_background_title", "settings_background_sub", "settings_background_warn_title", "settings_background_warn_body",
    "settings_background_warn_action", "settings_devtools_title", "settings_devtools_sub", "settings_update_sub", "row_update_title",
    "settings_ping_title", "settings_ping_sub", "settings_setup_title", "row_gesture_title", "row_wear_title", "row_wear_sub",
    "wear_title", "wear_smart_title", "wear_smart_sub",
    "conn_on", "conn_off", "conn_action_connect", "conn_action_disconnect", "conn_connecting", "dual_not_connected",
    "status_left", "status_right", "status_case", "anc_section", "anc_seg_off", "anc_seg_anc", "anc_need_ear",
    "anc_seg_adapt", "anc_seg_trans", "anc_mode_low", "anc_mode_medium", "anc_mode_high",
    "anc_mode_smart", "widget_low_latency",
    "status_in_ear", "status_in_case", "status_out", "row_game_title", "row_game_sub", "row_eq_title", "row_eq_sub", "row_dual_sub", "row_gesture_sub", "row_earbuds_sub",
    "eq_title", "eq_not_connected", "eq_recommended", "eq_basswave", "eq_basswave_sub", "eq_bass_low", "eq_bass_mid", "eq_bass_high", "eq_custom",
    "eq_rename", "eq_delete", "eq_add", "eq_save", "widget_style_title", "widget_style_classic", "widget_style_nothing", "widget_style_material",
    "theme_glass_gradient", "theme_glass_gradient_sub", "widget_style_title", "widget_style_classic", "widget_style_nothing", "widget_style_material", "widget_style_glass", "earbuds_title", "earbuds_section_features", "earbuds_section_about", "row_firmware_title", "firmware_dialog_title",
    "firmware_dialog_body", "dialog_close", "dialog_cancel", "dual_add_ok",
    "row_vocal_title", "row_vocal_sub", "row_wind_noise_title", "row_wind_noise_sub", "row_game_sound_title", "row_game_sound_sub", "row_smart_volume_title",
    "row_smart_volume_sub", "row_adaptive_volume_title", "row_adaptive_volume_sub", "row_adaptive_ear_title",
    "row_game_eq_title", "row_game_eq_sub",
    "row_adaptive_ear_sub", "row_sleep_title", "row_sleep_sub", "row_lost_title", "row_lost_title_experimental", "row_lost_sub", "row_speech_title", "row_speech_sub",
    "row_hearing_optimize_title", "row_hearing_optimize_sub", "hearing_optimize_confirm", "row_long_press_volume_title",
    "row_long_press_volume_sub", "row_head_motion_title", "row_head_motion_sub", "row_swift_pair_title",
    "row_swift_pair_sub", "row_power_saving_title", "row_power_saving_sub", "power_saving_confirm",
    "wear_firmware_title", "wear_firmware_sub", "row_find_title", "row_find_sub", "find_title", "find_hint", "find_stop",
    "find_play", "find_warn_title", "find_warn_msg", "find_warn_play",
    "earbuds_section_sounds", "row_alert_title", "tap_level_title", "tap_level_hint", "tap_level_warning",
    "game_sound_type_title", "game_sound_type_shooter", "game_sound_type_peace", "head_motion_type_title",
    "head_motion_nod", "head_motion_shake", "gesture_bud_left", "gesture_bud_right", "gesture_done", "fit_title",
    "fit_sub", "fit_hint", "fit_play", "fit_playing", "fit_keep", "fit_good", "fit_average", "fit_poor", "fit_perfect",
    "fit_adjust", "fit_adjust_tips", "fit_both", "fit_left", "fit_right", "fit_again", "fit_insert", "fit_failed",
    "pnc_title", "pnc_sub", "pnc_wear", "pnc_stored_title", "pnc_stored_body", "pnc_use", "pnc_test_again", "pnc_test_title", "pnc_test_body", "pnc_start", "pnc_testing", "pnc_done", "pnc_failed", "pnc_retry", "pnc_fail_quiet", "pnc_fail_fit", "pnc_fail_wind", "pnc_fail_still", "pnc_fail_audio",
    "model_title", "model_auto", "model_detected", "model_not_detected", "model_soundcore_auto",
    "dual_title", "dual_switch_sub", "dual_section_devices", "dual_section_all", "dual_connected", "dual_connected_this",
    "dual_add_title", "dual_add_sub", "dual_add_message", "dual_connect_q", "dual_disconnect_q", "dual_forget_body", "dual_preferred", "dual_preferred_auto",
    "dual_preferred_sub",
    "row_golden_title", "row_golden_sub", "golden_profiles", "golden_none", "golden_test_row", "golden_test_sub",
    "feature_applying", "feature_refused_missing", "feature_refused_now", "feature_not_changed", "feature_no_answer",
    "golden_test_title", "golden_prepare", "golden_start", "golden_scanning", "golden_scan_hint", "golden_left",
    "golden_right", "golden_step", "golden_next", "golden_finish", "golden_loud", "golden_creating", "golden_saved",
    "golden_saved_msg", "golden_stopped", "golden_stopped_music", "golden_stopped_wear", "golden_scan_failed", "golden_refused", "test_busy_other_device",
    "golden_again", "golden_boost", "eq_delete_confirm",
    "gesture_title", "gesture_section_not_in_call", "gesture_section_on_call", "gesture_write_note", "gesture_single",
    "gesture_double", "gesture_triple", "gesture_slide", "gesture_hold", "gesture_extra_long", "gesture_on_call_double_tap",
    "gesture_on_call_long_hold", "gesture_both_hold", "gesture_on_call_answer_end", "gesture_on_call_decline", "gesture_action_none",
    "gesture_action_play_pause", "gesture_action_prev", "gesture_action_next", "gesture_action_assistant",
    "gesture_action_game", "gesture_action_volume", "gesture_action_switch_track", "gesture_action_volume_up",
    "gesture_action_volume_down", "gesture_action_switch_device", "gesture_action_anc_on", "gesture_action_anc_adaptive",
    "gesture_action_anc_transparency", "gesture_action_anc_off", "gesture_action_anc_adaptive_short",
    "gesture_action_anc_transparency_short", "gesture_action_anc_off_short", "gesture_not_set", "gesture_hold_rule",
    "widget_mode_anc_high", "widget_mode_anc_low",
    // Built-in preset names (`protocol::eq_builtins`)
    "eq_balanced", "eq_clear_vocals", "eq_bass", "eq_classic", "eq_nature_balance", "eq_dynamic_bass",
    "eq_bass_boost", "eq_clear", "eq_gentle", "eq_default", "eq_dyn_simple", "eq_dyn_warm", "eq_dyn_punchy",
    "eq_dyn_real", "eq_hisaishi", "eq_bold", "eq_enco_x_classic", "eq_reno_dawn", "eq_hans_zimmer",
    "eq_natural_inspiration", "eq_reno_sunrise", "eq_punchy", "eq_spacious", "eq_reno_galaxy", "eq_ultimate",
    "eq_hd_clarity", "eq_pure_vocals", "eq_thundering_bass", "eq_clear_bass", "eq_dyn_featured", "eq_galactic", "eq_vibrant",
    "eq_dyn_vocal", "eq_clear_crisp",
    // Setup guide, Home layout, Edit preset, Test, Feedback, App update and the sheets.
    "welcome_title", "welcome_body", "welcome_done", "setup_look_title", "setup_look_body", "setup_perm_title",
    "setup_perm_body", "setup_perm_bt", "setup_perm_notif", "setup_allow", "setup_allowed", "setup_earbuds_title",
    "setup_earbuds_body", "setup_earbuds_none", "setup_earbuds_known", "setup_earbuds_unknown",
    "setup_earbuds_connected", "setup_earbuds_disconnected", "setup_earbuds_need_bt", "setup_earbuds_pair",
    "setup_bg_title", "setup_bg_body", "setup_battery_title", "setup_battery_sub", "setup_widgets_title",
    "setup_widgets_body", "setup_widgets_add", "setup_feedback_title", "setup_feedback_body", "setup_issues_body",
    "setup_ready_title", "setup_ready_body", "setup_skip", "setup_back", "setup_next",
    "layout_title", "layout_hint", "theme_wallpaper", "theme_wallpaper_sub", "widget_name", "widget_pages_name", "about_privacy_title", "about_privacy_body", "layout_done", "layout_cancel", "layout_show", "layout_hide",
    "test_section_diff", "test_diff_missing", "test_diff_extra", "test_diff_hidden", "test_try",
    "problem_sent", "problem_failed", "problem_log_sub",
    "update_unknown", "update_download", "update_downloading", "update_downloaded", "update_notes", "update_no_notes",
    "update_permission_title", "update_permission_body", "update_permission_action",
    "disconnect_title", "disconnect_body", "codec_dialog_deny",
    "crash_saved_to", "crash_share", "crash_share_title", "perm_title", "perm_body", "perm_action",
    "about_privacy_reply", "about_privacy_reset_sub", "about_privacy_reset_done", "issues_dialog_body", "issues_dialog_action",
    // The desktop tray menu.
    "tray_open", "tray_quit",
    // Desktop-only rows and the Tauri pages.
    "desktop_autostart_title", "desktop_autostart_sub", "desktop_devtools_sub", "desktop_copy_log", "desktop_dual_empty", "about_privacy_reset", "problem_capture_hint", "row_dual_title",
    "row_triple_title", "triple_switch_sub",
    // Soundcore pages (ui/app.js)
    "row_earbuds_title", "sc_action_anka", "sc_action_answer", "sc_action_bass_up", "sc_action_change_mode", "sc_action_lights", "sc_action_nap",
    "sc_action_noise", "sc_action_translation", "sc_adaptive_title", "sc_airplane_auto", "sc_airplane_manual", "sc_airplane_title",
    "sc_ambient_prompt_sub", "sc_ambient_prompt_title", "sc_anc_adaptive", "sc_anc_custom", "sc_anc_indoor", "sc_anc_level_title", "sc_anc_manual",
    "sc_anc_mode_title", "sc_anc_multi_scene", "sc_anc_outdoor", "sc_anc_transport", "sc_auto_off_body", "sc_auto_off_prompt_sub",
    "sc_auto_off_prompt_title", "sc_auto_off_title", "sc_auto_play_sub", "sc_auto_play_title", "sc_auto_switch_sub", "sc_auto_switch_title",
    "sc_balance_center", "sc_balance_left", "sc_balance_right", "sc_balance_title", "sc_buttons_pair_note", "sc_buttons_sub", "sc_case_language_title",
    "sc_color_blue", "sc_color_cyan", "sc_color_green", "sc_color_orange", "sc_color_purple", "sc_color_red", "sc_color_white", "sc_color_yellow",
    "sc_controls_on_sub", "sc_controls_on_title", "sc_cycle_rule", "sc_cycle_title", "sc_find_both", "sc_find_sub", "sc_db", "sc_db_value", "sc_default_listening_title",
    "sc_device_forget", "sc_dolby_sub", "sc_dolby_title", "sc_easy_chat_sub", "sc_environment_sub", "sc_environment_title", "sc_eq_acoustic",
    "sc_eq_balanced", "sc_eq_bass_booster", "sc_eq_bass_reducer", "sc_eq_classical", "sc_eq_custom", "sc_eq_dance", "sc_eq_deep", "sc_eq_electronic",
    "sc_eq_flat", "sc_eq_hip_hop", "sc_eq_jazz", "sc_eq_latin", "sc_eq_lounge", "sc_eq_piano", "sc_eq_podcast", "sc_eq_pop", "sc_eq_presets",
    "sc_eq_rnb", "sc_eq_rock", "sc_eq_signature", "sc_eq_small_speakers", "sc_eq_spoken_word", "sc_eq_treble_booster", "sc_eq_treble_reducer",
    "sc_eq_volume_booster", "sc_firmware_lr", "sc_forget_q", "sc_group_buttons", "sc_group_call_left", "sc_group_call_right", "sc_group_case",
    "sc_group_easy_chat", "sc_group_lights", "sc_group_mfb", "sc_group_sleep", "sc_hey_anka_sub", "sc_hey_anka_title", "sc_hz", "sc_incoming_calls_sub",
    "sc_incoming_calls_title", "sc_khz", "sc_lang_chinese", "sc_lang_english", "sc_lang_japanese", "sc_leak_sub", "sc_leak_title", "sc_level_moderate",
    "sc_level_n", "sc_level_strong", "sc_level_weak", "sc_lights_sub", "sc_listening_bluetooth", "sc_listening_local", "sc_listening_title",
    "sc_low_battery_sub", "sc_low_battery_title", "sc_minutes", "sc_mode_anc", "sc_mode_normal", "sc_mode_prompt_sub", "sc_mode_prompt_title",
    "sc_multi_scene_title", "sc_noise_high", "sc_noise_hint", "sc_noise_low", "sc_noise_medium", "sc_part_air_pressure", "sc_part_atmospheric",
    "sc_part_brightness", "sc_part_case_spatial", "sc_part_color", "sc_part_content", "sc_part_effect", "sc_part_find_device", "sc_part_lights_mode",
    "sc_part_lights_off", "sc_part_minutes", "sc_part_remote_camera", "sc_part_sleep_action", "sc_part_wait", "sc_personal_anc_sub",
    "sc_personal_anc_title", "sc_press_firm", "sc_press_medium", "sc_press_slide_down", "sc_press_slide_up", "sc_press_soft", "sc_press_title",
    "sc_realtime_sub", "sc_realtime_title", "sc_refresh_10s", "sc_refresh_1m", "sc_refresh_body", "sc_refresh_realtime", "sc_refresh_title", "sc_reset",
    "sc_reset_buttons_body", "sc_reset_buttons_sub", "sc_reset_buttons_title", "sc_seconds", "sc_section_about", "sc_section_controls",
    "sc_section_earbuds", "sc_section_volume", "sc_sensitivity_title", "sc_serial_title", "sc_side_tone_sub", "sc_side_tone_title", "sc_sleep_anc_sub",
    "sc_sleep_anc_title", "sc_surround_sub", "sc_surround_title", "sc_timer_sub", "sc_timer_title", "sc_touch_lock_sub", "sc_touch_lock_title",
    "sc_touch_tone_sub", "sc_touch_tone_title", "sc_transparency_full", "sc_transparency_level_title", "sc_transparency_talk", "sc_transparency_title",
    "sc_transparency_vocal", "sc_transport_bus", "sc_transport_car", "sc_transport_plane", "sc_transport_title", "sc_transport_train", "sc_unknown",
    "sc_val_breathing", "sc_val_fixed", "sc_val_flash", "sc_val_gaming", "sc_val_head_tracking", "sc_val_light_on", "sc_val_movie", "sc_val_music",
    "sc_val_music_follows", "sc_val_pause", "sc_val_play_local", "sc_voice_prompt_sub", "sc_voice_prompt_title", "sc_volume_limit_db_title",
    "sc_volume_limit_sub", "sc_volume_limit_title", "sc_wearing_tone_sub", "sc_wearing_tone_title", "sc_wind_detected", "sc_wind_sub",
];

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("android:{name}=\"");
    let start = tag.find(&key)? + key.len();
    Some(&tag[start..start + tag[start..].find('"')?])
}

/// Only what these icons use: paths with fill / stroke, groups with rotation / translation.
/// Anything else fails the build rather than drawing a wrong icon.
fn vector_to_svg(xml: &str) -> String {
    assert!(!xml.contains("<clip-path"), "clip-path not supported");
    let vw = attr(xml, "viewportWidth").unwrap();
    let vh = attr(xml, "viewportHeight").unwrap();
    let mut svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {vw} {vh}" width="{vw}" height="{vh}">"#);
    let body = &xml[xml.find("<vector").unwrap()..];
    for (i, tag) in body.split('<').enumerate().skip(1) {
        if tag.starts_with("/group") { svg += "</g>"; continue; }
        if tag.starts_with("group") {
            let tag = &tag[..tag.find('>').unwrap()];
            let a = |n| attr(tag, n).unwrap_or("0");
            let s = |n| attr(tag, n).unwrap_or("1");
            // Android's order: translate, then rotate and scale around the pivot.
            let (px, py) = (a("pivotX"), a("pivotY"));
            write!(svg, r#"<g transform="translate({} {}) translate({px} {py}) rotate({}) scale({} {}) translate(-{px} -{py})">"#,
                a("translateX"), a("translateY"), a("rotation"), s("scaleX"), s("scaleY")).unwrap();
            continue;
        }
        if !tag.starts_with("path") { assert!(i == 0 || !tag.starts_with(char::is_alphabetic) || tag.starts_with("vector"), "unsupported <{tag}"); continue; }
        let tag = &tag[..tag.find("/>").unwrap()];
        let fill = attr(tag, "fillColor").unwrap_or("none");
        write!(svg, r#"<path d="{}" fill="{fill}""#, attr(tag, "pathData").unwrap()).unwrap();
        if attr(tag, "fillType") == Some("evenOdd") { svg += r#" fill-rule="evenodd""#; }
        if let Some(c) = attr(tag, "strokeColor") {
            write!(svg, r#" stroke="{c}" stroke-width="{}""#, attr(tag, "strokeWidth").unwrap_or("1")).unwrap();
            if let Some(v) = attr(tag, "strokeLineCap") { write!(svg, r#" stroke-linecap="{v}""#).unwrap(); }
            if let Some(v) = attr(tag, "strokeLineJoin") { write!(svg, r#" stroke-linejoin="{v}""#).unwrap(); }
        }
        svg += "/>";
    }
    svg + "</svg>"
}

/// `<string name="key">text</string>` with Android's escapes undone.
fn android_string(xml: &str, key: &str) -> Option<String> {
    let open = format!("<string name=\"{key}\"");
    let start = xml.find(&open)?;
    let body_start = start + xml[start..].find('>')? + 1;
    let body = &xml[body_start..body_start + xml[body_start..].find("</string>")?];
    Some(body.trim_matches('"').replace("\\'", "'").replace("\\\"", "\"").replace("\\n", "\n")
        .replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">"))
        .map(|t| numeric_entities(&t))
}

/// `&#8230;` and `&#x2026;` become the character.
fn numeric_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("&#") {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 2..];
        let decoded = tail.find(';').and_then(|e| {
            let n = &tail[..e];
            let code = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse::<u32>().ok(), |h| u32::from_str_radix(h, 16).ok())?;
            Some((char::from_u32(code)?, e + 1))
        });
        match decoded {
            Some((c, used)) => { out.push(c); rest = &tail[used..]; }
            None => { out.push_str("&#"); rest = tail; }
        }
    }
    out.push_str(rest);
    out
}

/// The launcher SVG as a PNG-in-ICO file, compiled by mingw's windres (`WINDRES` overrides) and linked in.
/// Without windres the exe builds with no icon and a warning: a native Windows build needs only Rust.
fn exe_icon(svg: &str, out: &str) {
    let tree = resvg::usvg::Tree::from_str(svg, &Default::default()).unwrap();
    let sizes = [16u32, 24, 32, 48, 64, 256];
    let pngs: Vec<Vec<u8>> = sizes.iter().map(|&n| {
        let mut pm = resvg::tiny_skia::Pixmap::new(n, n).unwrap();
        let s = n as f32 / tree.size().width();
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(s, s), &mut pm.as_mut());
        pm.encode_png().unwrap()
    }).collect();
    // ICONDIR, one ICONDIRENTRY per size (0 = 256 px), then the PNGs.
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len();
    for (&n, png) in sizes.iter().zip(&pngs) {
        let b = if n >= 256 { 0 } else { n as u8 };
        ico.extend([b, b, 0, 0, 1, 0, 32, 0]);
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        offset += png.len();
    }
    for png in &pngs { ico.extend(png); }
    let dir = Path::new(out);
    fs::write(dir.join("quickbuds.ico"), ico).unwrap();
    fs::write(dir.join("icon.rc"), "1 ICON \"quickbuds.ico\"\n").unwrap();
    let windres = env::var("WINDRES").unwrap_or_else(|_| "x86_64-w64-mingw32-windres".into());
    let ok = std::process::Command::new(&windres).current_dir(dir)
        .args(["icon.rc", "-O", "coff", "-o", "icon.o"]).status().is_ok_and(|s| s.success());
    println!("cargo:rerun-if-env-changed=WINDRES");
    if !ok {
        println!("cargo:warning={windres} failed: the exe has no icon. Install mingw-w64 or set WINDRES.");
        return;
    }
    println!("cargo:rustc-link-arg-bins={}", dir.join("icon.o").display());
}

/// Icons, strings and the Windows exe icon from the phone app's resources.
fn generate() {
    let out = env::var("OUT_DIR").unwrap();

    let mut icons = String::new();
    for name in ICONS {
        let path = format!("{RES}/drawable/{name}.xml");
        println!("cargo:rerun-if-changed={path}");
        let svg = vector_to_svg(&fs::read_to_string(&path).unwrap());
        writeln!(icons, "pub const {}: &str = {svg:?};", name.trim_start_matches("ic_").to_uppercase()).unwrap();
    }
    // The launcher icon: the adaptive foreground on its black background, cut to the 72-unit safe
    // zone with the rounded-square mask.
    let fg_path = format!("{RES}/drawable/ic_launcher_foreground.xml");
    println!("cargo:rerun-if-changed={fg_path}");
    let fg = vector_to_svg(&fs::read_to_string(&fg_path).unwrap());
    let body = &fg[fg.find('>').unwrap() + 1..];
    let launcher = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="18 18 72 72" width="72" height="72"><rect x="18" y="18" width="72" height="72" rx="16" fill="#000000"/>{body}"##);
    writeln!(icons, "pub const LAUNCHER: &str = {launcher:?};").unwrap();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && env::var("CARGO_PKG_NAME").as_deref() != Ok("quickbuds-tauri") { exe_icon(&launcher, &out); }
    fs::write(Path::new(&out).join("icons.rs"), icons).unwrap();

    // (locale tag, values) per `values-*` folder; "" is the English default.
    let mut table = String::from("pub const KEYS: &[&str] = &[");
    for k in STRINGS { write!(table, "{k:?},").unwrap(); }
    table += "];\npub const LOCALES: &[(&str, &[Option<&str>])] = &[\n";
    let mut dirs: Vec<_> = fs::read_dir(RES).unwrap().flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n == "values" || n.starts_with("values-") && Path::new(&format!("{RES}/{n}/strings.xml")).exists())
        .collect();
    dirs.sort();
    for dir in dirs {
        let path = format!("{RES}/{dir}/strings.xml");
        println!("cargo:rerun-if-changed={path}");
        let xml = fs::read_to_string(&path).unwrap();
        // values-zh-rCN -> zh-CN
        let tag = dir.trim_start_matches("values").trim_start_matches('-').replace("-r", "-");
        write!(table, "({tag:?}, &[").unwrap();
        for k in STRINGS { write!(table, "{:?},", android_string(&xml, k)).unwrap(); }
        table += "]),\n";
    }
    table += "];\n";
    fs::write(Path::new(&out).join("strings.rs"), table).unwrap();

    // `t()` panics on a key missing here: fail the build on any Android key the source names but STRINGS lacks.
    let base = fs::read_to_string(format!("{RES}/values/strings.xml")).unwrap();
    fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for f in fs::read_dir(dir).unwrap().flatten() {
            let p = f.path();
            if p.is_dir() { sources(&p, out); } else if p.extension().is_some_and(|e| e == "rs") { out.push(p); }
        }
    }
    let mut files = vec![];
    sources(Path::new("src"), &mut files);
    for f in files {
        println!("cargo:rerun-if-changed={}", f.display());
        let src = fs::read_to_string(&f).unwrap();
        for k in src.split('"').skip(1).step_by(2) {
            let known = !k.is_empty() && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                && base.contains(&format!("<string name=\"{k}\""));
            assert!(!known || STRINGS.contains(&k), "src uses string \"{k}\": add it to STRINGS");
        }
    }

}
