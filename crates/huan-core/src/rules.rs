use crate::models::{AppRule, DeviceRecord, ForegroundApp, SceneRule, TargetSpec};

/// Pick the first enabled rule matching the executable name and optional window title.
/// Rules are evaluated by list order, so callers can express priority by reordering.
pub fn match_rule<'a>(rules: &'a [AppRule], app: &ForegroundApp) -> Option<&'a AppRule> {
    if app.process_name.trim().is_empty() {
        return None;
    }
    let process = app.process_name.trim();
    let title = app.window_title.to_lowercase();
    rules.iter().find(|rule| {
        if !rule.enabled {
            return false;
        }
        if !rule.process_name.trim().eq_ignore_ascii_case(process) {
            return false;
        }
        let keyword = rule.window_title_contains.trim().to_lowercase();
        keyword.is_empty() || title.contains(&keyword)
    })
}

/// Find the first enabled v2 scene that applies to this device and whose process
/// name / optional title filter matches the foreground window.
pub fn match_scene<'a>(
    scenes: &'a [SceneRule],
    app: &ForegroundApp,
    device: &DeviceRecord,
) -> Option<&'a SceneRule> {
    if app.process_name.trim().is_empty() {
        return None;
    }
    scenes
        .iter()
        .find(|scene| scene.applies_to(device) && scene.matches_app(app))
}

/// Resolve the desired target for one device. When no scene matches, the
/// device's own fallback is used. An explicit `keep` target inside a matched
/// scene is intentionally preserved (it does not fall through to fallback).
pub fn desired_target_for_device(
    scenes: &[SceneRule],
    app: &ForegroundApp,
    device: &DeviceRecord,
) -> (Option<String>, TargetSpec) {
    desired_target_for_device_with_fallback(scenes, app, device, &device.fallback)
}

/// Same as `desired_target_for_device`, with an explicit fallback target.
/// HubService uses the user-facing device default here; the legacy
/// `DeviceRecord.fallback` field stays read-only for compatibility.
pub fn desired_target_for_device_with_fallback(
    scenes: &[SceneRule],
    app: &ForegroundApp,
    device: &DeviceRecord,
    fallback: &TargetSpec,
) -> (Option<String>, TargetSpec) {
    match match_scene(scenes, app, device) {
        Some(scene) => (Some(scene.id.clone()), scene.resolve_target(device)),
        None => (None, fallback.clone()),
    }
}

/// Provider-neutral scene evaluation. WLMouse devices keep using
/// `desired_target_for_device`; other vendors can reuse the exact same rules
/// with their own stable id/model namespace and fallback target.
pub fn desired_target_for_identity(
    scenes: &[SceneRule],
    app: &ForegroundApp,
    device_id: &str,
    model_key: &str,
    fallback: &TargetSpec,
) -> (Option<String>, TargetSpec) {
    let matched = if app.process_name.trim().is_empty() {
        None
    } else {
        scenes
            .iter()
            .find(|scene| scene.applies_to_identity(device_id) && scene.matches_app(app))
    };
    match matched {
        Some(scene) => (Some(scene.id.clone()), scene.resolve_target_for_identity(device_id, model_key)),
        None => (None, fallback.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn rule(id: &str, process: &str, title: &str, profile: u8, enabled: bool) -> AppRule {
        AppRule {
            id: id.into(),
            process_name: process.into(),
            window_title_contains: title.into(),
            profile,
            enabled,
            note: String::new(),
            created_at: crate::models::now_iso(),
        }
    }

    fn app(process: &str, title: &str) -> ForegroundApp {
        ForegroundApp {
            process_name: process.into(),
            executable_path: String::new(),
            window_title: title.into(),
            pid: 1,
        }
    }

    #[test]
    fn matches_process_name_case_insensitively() {
        let rules = vec![rule("1", "VALORANT-Win64-Shipping.exe", "", 1, true)];
        assert_eq!(
            match_rule(&rules, &app("valorant-win64-shipping.EXE", "VALORANT")).unwrap().profile,
            1
        );
    }

    #[test]
    fn title_filter_is_case_insensitive_unicode() {
        let rules = vec![
            rule("1", "Code.exe", "工作区 A", 2, true),
            rule("2", "Code.exe", "", 3, true),
        ];
        assert_eq!(match_rule(&rules, &app("Code.exe", "项目 - 工作区 a")).unwrap().id, "1");
        assert_eq!(match_rule(&rules, &app("Code.exe", "游戏源码")).unwrap().id, "2");
    }

    #[test]
    fn first_enabled_rule_wins_and_disabled_is_skipped() {
        let rules = vec![
            rule("disabled", "game.exe", "", 1, false),
            rule("general", "game.exe", "", 3, true),
            rule("specific", "game.exe", "Raid", 2, true),
        ];
        let app = app("game.exe", "Raid Night");
        assert_eq!(match_rule(&rules, &app).unwrap().id, "general");
    }

    #[test]
    fn empty_foreground_and_unmatched_return_none() {
        let rules = vec![rule("1", "game.exe", "", 1, true)];
        assert!(match_rule(&rules, &app("other.exe", "Game")).is_none());
        assert!(match_rule(&rules, &app("", "Game")).is_none());
    }

    fn device(id: &str, model: &str) -> DeviceRecord {
        DeviceRecord {
            id: id.into(),
            model_key: model.into(),
            display_name: id.into(),
            demo: true,
            fallback: TargetSpec::Keep,
            preferred_channel: None,
            created_at: crate::models::now_iso(),
        }
    }

    fn scene(id: &str, process: &str, scope: &str, ids: &[&str], targets: &[(&str, TargetSpec)]) -> SceneRule {
        SceneRule {
            id: id.into(),
            process_name: process.into(),
            window_title_contains: String::new(),
            enabled: true,
            scope: scope.into(),
            device_ids: ids.iter().map(|v| v.to_string()).collect(),
            targets: targets
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect::<BTreeMap<_, _>>(),
            note: String::new(),
            created_at: crate::models::now_iso(),
        }
    }

    #[test]
    fn scene_resolves_target_per_device_then_model_then_default() {
        let huan = device("huan", "huan");
        let ying = device("ying", "ying");
        let beast = device("beast", "beast-x");
        let scenes = vec![scene(
            "ps",
            "Photoshop.exe",
            "all",
            &[],
            &[
                ("device:huan", TargetSpec::Onboard { slot: 2 }),
                ("model:ying", TargetSpec::Onboard { slot: 1 }),
                ("default", TargetSpec::Keep),
            ],
        )];
        let app = app("photoshop.EXE", "project");
        assert_eq!(
            desired_target_for_device(&scenes, &app, &huan),
            (Some("ps".into()), TargetSpec::Onboard { slot: 2 })
        );
        assert_eq!(
            desired_target_for_device(&scenes, &app, &ying).1,
            TargetSpec::Onboard { slot: 1 }
        );
        assert_eq!(desired_target_for_device(&scenes, &app, &beast).1, TargetSpec::Keep);
    }

    #[test]
    fn scene_scope_and_priority_are_device_specific() {
        let huan = device("huan", "huan");
        let ying = device("ying", "ying");
        let scenes = vec![
            scene("ying-only", "Code.exe", "devices", &["ying"], &[("default", TargetSpec::Onboard { slot: 3 })]),
            scene("all-code", "Code.exe", "all", &[], &[("default", TargetSpec::Onboard { slot: 1 })]),
        ];
        let current = app("Code.exe", "workspace");
        assert_eq!(match_scene(&scenes, &current, &huan).unwrap().id, "all-code");
        assert_eq!(match_scene(&scenes, &current, &ying).unwrap().id, "ying-only");
        assert!(match_scene(&scenes, &app("Other.exe", "x"), &ying).is_none());
    }

    #[test]
    fn explicit_keep_does_not_fall_through_to_device_fallback() {
        let mut huan = device("huan", "huan");
        huan.fallback = TargetSpec::Onboard { slot: 2 };
        let scenes = vec![scene(
            "keep-it",
            "game.exe",
            "all",
            &[],
            &[("default", TargetSpec::Keep)],
        )];
        let (rule, target) = desired_target_for_device(&scenes, &app("game.exe", ""), &huan);
        assert_eq!(rule.as_deref(), Some("keep-it"));
        assert_eq!(target, TargetSpec::Keep);
        let (rule, target) = desired_target_for_device(&scenes, &app("other.exe", ""), &huan);
        assert!(rule.is_none());
        assert_eq!(target, TargetSpec::Onboard { slot: 2 });
    }
}
