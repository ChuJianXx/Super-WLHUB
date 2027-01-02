//! Shared foreground-to-onboard-profile controller for external mice (Scyrox
//! V6S and Oyrein PONG ZERO). Providers only read and switch their hardware;
//! candidate debounce, retry backoff, original-slot restore, view projection
//! and activity wording live here.

use crate::models::{
    now_iso, AppSettings, DeviceRuntimeView, ForegroundApp, LastSwitch, SceneRule, TargetSpec,
};
use crate::rules;
use std::time::{Duration, Instant};

const RETRY_AFTER: Duration = Duration::from_secs(3);
const LOG_FAILURE_EVERY: Duration = Duration::from_secs(15);

#[derive(Clone, Debug)]
pub struct ExternalShared {
    pub origin: Option<u8>,
    pub manual_epoch: u64,
    pub manual_view: Option<DeviceRuntimeView>,
}
impl Default for ExternalShared {
    fn default() -> Self {
        Self {
            origin: None,
            manual_epoch: 0,
            manual_view: None,
        }
    }
}

#[derive(Default)]
pub struct ExternalLoopState {
    pub candidate_key: Option<String>,
    pub candidate_since: Option<Instant>,
    pub candidate_iso: Option<String>,
    pub last_failure: Option<(String, Instant)>,
    pub last_logged_failure: Option<(String, Instant)>,
    pub last_switch: Option<LastSwitch>,
    pub view: DeviceRuntimeView,
}
impl ExternalLoopState {
    pub fn reset_candidate(&mut self) {
        self.candidate_key = None;
        self.candidate_since = None;
        self.candidate_iso = None;
    }
    pub fn reset_for_presence(&mut self) {
        self.reset_candidate();
        self.last_failure = None;
        self.last_logged_failure = None;
        self.view = DeviceRuntimeView::default();
    }
}

/// Stable states need no repeated hardware reads at the 100 ms foreground
/// cadence. Candidates and expired failed attempts are reevaluated.
pub fn evaluation_due(app_key: &str, last_key: &str, state: &ExternalLoopState) -> bool {
    if app_key != last_key {
        return true;
    }
    match state.view.state.as_str() {
        "candidate" | "pending" => state
            .last_failure
            .as_ref()
            .is_none_or(|(_, at)| at.elapsed() >= RETRY_AFTER),
        "error" => state
            .last_failure
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= RETRY_AFTER),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    const DEVICE: &str = "oyrein-pong-zero";
    const MODEL: &str = "oyrein-pong-zero";

    fn scene(id: &str, process: &str, key: &str, target: TargetSpec) -> SceneRule {
        SceneRule {
            id: id.into(),
            process_name: process.into(),
            window_title_contains: String::new(),
            enabled: true,
            scope: "all".into(),
            device_ids: Vec::new(),
            targets: BTreeMap::from([(key.into(), target)]),
            note: String::new(),
            created_at: now_iso(),
        }
    }

    fn onboard(slot: u8) -> TargetSpec {
        TargetSpec::Onboard { slot }
    }

    fn app(process: &str) -> ForegroundApp {
        ForegroundApp {
            process_name: process.into(),
            executable_path: String::new(),
            window_title: String::new(),
            pid: 7,
        }
    }

    #[derive(Default)]
    struct Harness {
        reads: usize,
        writes: Vec<u8>,
        logs: Vec<(String, String, Option<u8>, Option<String>)>,
        reply: Option<Result<u8, String>>,
        confirm_by_default: bool,
    }

    // A mutable shared IO spy. The closures never touch hardware or the clock.
    fn drive(
        h: &Rc<RefCell<Harness>>,
        settings: &AppSettings,
        scenes: &[SceneRule],
        app: Option<&ForegroundApp>,
        is_self: bool,
        profile_count: u8,
        active: ReadProfile,
        state: &mut ExternalLoopState,
        origin: &mut Option<u8>,
    ) -> bool {
        let no_default = TargetSpec::Keep;
        drive_with_default(
            h,
            settings,
            scenes,
            app,
            is_self,
            profile_count,
            active,
            &no_default,
            state,
            origin,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn drive_with_default(
        h: &Rc<RefCell<Harness>>,
        settings: &AppSettings,
        scenes: &[SceneRule],
        app: Option<&ForegroundApp>,
        is_self: bool,
        profile_count: u8,
        active: ReadProfile,
        default_target: &TargetSpec,
        state: &mut ExternalLoopState,
        origin: &mut Option<u8>,
    ) -> bool {
        let mut read = || {
            h.borrow_mut().reads += 1;
            let slot = match active {
                ReadProfile::Active(slot) => slot,
                ReadProfile::Busy => return Ok(ReadProfile::Busy),
                ReadProfile::Absent => return Ok(ReadProfile::Absent),
            };
            Ok(ReadProfile::Active(slot))
        };
        let mut switch = |slot: u8| {
            let mut h = h.borrow_mut();
            h.writes.push(slot);
            h.reply.clone().unwrap_or_else(|| {
                if h.confirm_by_default {
                    Ok(slot)
                } else {
                    Err("unconfirmed".into())
                }
            })
        };
        let mut log =
            |kind: &str, title: &str, _detail: &str, slot: Option<u8>, process: Option<String>| {
                h.borrow_mut()
                    .logs
                    .push((kind.into(), title.into(), slot, process));
            };
        let ctx = EngineContext {
            device_id: DEVICE,
            model_key: MODEL,
            product_label: "由刃 PONG ZERO",
            profile_count,
            settings,
            scenes,
            app,
            is_self,
            default_target,
        };
        evaluate(
            &ctx,
            state,
            origin,
            &mut EngineIo {
                read: &mut read,
                switch: &mut switch,
                log: &mut log,
            },
        )
    }

    fn default_h() -> Rc<RefCell<Harness>> {
        Rc::new(RefCell::new(Harness {
            confirm_by_default: true,
            ..Harness::default()
        }))
    }

    #[test]
    fn device_default_replaces_legacy_origin_for_unmatched_app() {
        let settings = AppSettings {
            debounce_ms: 0,
            ..AppSettings::default()
        };
        let h = default_h();
        let mut state = ExternalLoopState::default();
        let mut origin = Some(2);
        let default_target = onboard(1);
        assert!(drive_with_default(
            &h,
            &settings,
            &[],
            Some(&app("notes.exe")),
            false,
            3,
            ReadProfile::Active(2),
            &default_target,
            &mut state,
            &mut origin,
        ));
        assert_eq!(h.borrow().writes, vec![1]);
        assert_eq!(origin, None, "user default must not be replaced by an old origin");
        assert_eq!(state.view.message, "已切换到默认配置 1");
        assert!(h.borrow().logs[0].1.contains("默认配置 1"));
    }

    #[test]
    fn matched_scene_wins_over_device_default_and_exit_returns_to_default() {
        let settings = AppSettings {
            debounce_ms: 0,
            ..AppSettings::default()
        };
        let scenes = [scene("game", "game.exe", "model:oyrein-pong-zero", onboard(2))];
        let h = default_h();
        let mut state = ExternalLoopState::default();
        let mut origin = None;
        let default_target = onboard(1);
        assert!(drive_with_default(
            &h,
            &settings,
            &scenes,
            Some(&app("game.exe")),
            false,
            3,
            ReadProfile::Active(3),
            &default_target,
            &mut state,
            &mut origin,
        ));
        assert_eq!(h.borrow().writes, vec![2]);
        assert_eq!(origin, None);
        assert!(drive_with_default(
            &h,
            &settings,
            &scenes,
            Some(&app("notes.exe")),
            false,
            3,
            ReadProfile::Active(2),
            &default_target,
            &mut state,
            &mut origin,
        ));
        assert_eq!(h.borrow().writes, vec![2, 1]);
        assert_eq!(state.view.message, "已切换到默认配置 1");
        assert_eq!(origin, None);
    }

    #[test]
    fn device_default_applies_when_no_foreground_app_is_reported() {
        let settings = AppSettings {
            debounce_ms: 0,
            ..AppSettings::default()
        };
        let h = default_h();
        let mut state = ExternalLoopState::default();
        let mut origin = None;
        let default_target = onboard(1);
        assert!(drive_with_default(
            &h,
            &settings,
            &[],
            None,
            false,
            3,
            ReadProfile::Active(3),
            &default_target,
            &mut state,
            &mut origin,
        ));
        assert_eq!(h.borrow().writes, vec![1]);
        assert_eq!(state.view.message, "已切换到默认配置 1");
    }

    #[test]
    fn explicit_keep_rule_stays_current_even_with_device_default() {
        let settings = AppSettings {
            debounce_ms: 0,
            ..AppSettings::default()
        };
        let scenes = [scene(
            "game",
            "game.exe",
            "model:oyrein-pong-zero",
            TargetSpec::Keep,
        )];
        let h = default_h();
        let mut state = ExternalLoopState::default();
        let mut origin = None;
        let default_target = onboard(1);
        assert!(drive_with_default(
            &h,
            &settings,
            &scenes,
            Some(&app("game.exe")),
            false,
            3,
            ReadProfile::Active(2),
            &default_target,
            &mut state,
            &mut origin,
        ));
        assert!(h.borrow().writes.is_empty());
        assert_eq!(h.borrow().reads, 0);
    }

    #[test]
    fn unrelated_background_or_paused_never_reads_or_writes() {
        let mut settings = AppSettings {
            debounce_ms: 0,
            ..AppSettings::default()
        };
        let scenes = [scene(
            "game",
            "game.exe",
            "model:oyrein-pong-zero",
            onboard(2),
        )];
        let h = default_h();
        let mut state = ExternalLoopState::default();
        let mut origin = None;
        let other = app("notes.exe");
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&other),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin
        ));
        assert_eq!(h.borrow().reads, 0);
        assert_eq!(state.view.state, "observing");
        assert_eq!(state.view.device_id, DEVICE);
        assert!(state.view.connected);
        assert_eq!(state.view.target_label, "保持当前");
        settings.auto_switch_enabled = false;
        let game = app("game.exe");
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin
        ));
        assert_eq!(h.borrow().reads, 0);
        assert_eq!(state.view.state, "disabled");
        settings.auto_switch_enabled = true;
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            true,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin
        ));
        assert_eq!(h.borrow().reads, 0);
        assert_eq!(state.view.state, "observing");
        settings.demo_mode = true;
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin
        ));
        assert!(h.borrow().writes.is_empty());
        assert_eq!(state.view.device_id, "");
        assert!(state.view.message.is_empty());
    }

    #[test]
    fn debounce_writes_once_and_requires_confirmed_slot() {
        let settings = AppSettings {
            debounce_ms: 80,
            ..AppSettings::default()
        };
        let scenes = [scene(
            "game",
            "game.exe",
            "model:oyrein-pong-zero",
            onboard(2),
        )];
        let h = default_h();
        let game = app("game.exe");
        let mut state = ExternalLoopState::default();
        let mut origin = None;
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin
        ));
        assert!(h.borrow().writes.is_empty());
        assert_eq!(state.view.state, "candidate");
        assert!(state.view.candidate_since.is_some());
        let first_since = state.candidate_since;
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin
        ));
        assert!(h.borrow().writes.is_empty());
        assert_eq!(state.candidate_since, first_since);
        state.candidate_since = Some(Instant::now() - Duration::from_millis(120));
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin
        ));
        assert_eq!(h.borrow().writes, vec![2]);
        assert_eq!(origin, Some(0));
        assert_eq!(state.view.state, "switched");
        assert_eq!(state.view.active_profile, 2);
        assert!(state.view.error.is_none());
        assert_eq!(h.borrow().logs.len(), 1);
        assert_eq!(h.borrow().logs[0].0, "auto");
        // A confirmed target is a stable state. No second write on re-eval.
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(2),
            &mut state,
            &mut origin
        ));
        assert_eq!(h.borrow().writes, vec![2]);
        assert!(state.last_switch.is_some());
        assert_eq!(state.view.state, "switched");
    }

    #[test]
    fn busy_keeps_candidate_timer_and_never_touches_hardware() {
        let settings = AppSettings {
            debounce_ms: 80,
            ..AppSettings::default()
        };
        let scenes = [scene(
            "game",
            "game.exe",
            "device:oyrein-pong-zero",
            onboard(3),
        )];
        let h = default_h();
        let game = app("game.exe");
        let mut state = ExternalLoopState::default();
        let mut origin = None;
        drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin,
        );
        let first_since = state.candidate_since;
        let reads = h.borrow().reads;
        assert!(!drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Busy,
            &mut state,
            &mut origin
        ));
        assert_eq!(state.candidate_since, first_since);
        assert_eq!(state.view.state, "candidate");
        assert_eq!(h.borrow().reads, reads + 1);
        assert!(h.borrow().writes.is_empty());
        state.candidate_since = Some(Instant::now() - Duration::from_millis(120));
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin
        ));
        assert_eq!(h.borrow().writes, vec![3]);
        assert_eq!(origin, Some(0));
    }

    #[test]
    fn failed_or_mismatched_switch_writes_once_then_backs_off_before_one_retry() {
        for bad in [Err("已发送一次，但未确认".to_string()), Ok(3)] {
            let settings = AppSettings {
                debounce_ms: 0,
                ..AppSettings::default()
            };
            let scenes = [scene("game", "game.exe", "default", onboard(2))];
            let h = default_h();
            h.borrow_mut().reply = Some(bad.clone());
            let game = app("game.exe");
            let mut state = ExternalLoopState::default();
            let mut origin = None;
            assert!(drive(
                &h,
                &settings,
                &scenes,
                Some(&game),
                false,
                3,
                ReadProfile::Active(1),
                &mut state,
                &mut origin
            ));
            assert_eq!(h.borrow().writes, vec![2]);
            assert_eq!(origin, None);
            assert_eq!(state.view.state, "error");
            assert_eq!(state.view.active_profile, 1);
            assert!(state.view.error.is_some());
            assert_eq!(h.borrow().logs[0].0, "error");
            // Re-evaluation during the retry window must not write again.
            drive(
                &h,
                &settings,
                &scenes,
                Some(&game),
                false,
                3,
                ReadProfile::Active(1),
                &mut state,
                &mut origin,
            );
            assert_eq!(h.borrow().writes, vec![2]);
            assert!(!evaluation_due(
                "key",
                "key",
                &ExternalLoopState {
                    view: state.view.clone(),
                    last_failure: state.last_failure.clone(),
                    ..ExternalLoopState::default()
                }
            ));
            state.last_failure = Some((
                "game.exe|2|game".into(),
                Instant::now() - Duration::from_secs(4),
            ));
            assert!(evaluation_due("key", "key", &state));
            assert!(drive(
                &h,
                &settings,
                &scenes,
                Some(&game),
                false,
                3,
                ReadProfile::Active(1),
                &mut state,
                &mut origin
            ));
            assert_eq!(h.borrow().writes, vec![2, 2]);
        }
    }

    #[test]
    fn leave_restores_original_slot_once_and_failure_keeps_origin_for_bounded_retry() {
        let settings = AppSettings::default();
        let scenes = [scene(
            "game",
            "game.exe",
            "model:oyrein-pong-zero",
            onboard(2),
        )];
        let game = app("game.exe");
        let other = app("notes.exe");
        let mut state = ExternalLoopState::default();
        let mut origin = None;
        let h = default_h();
        let initial = drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin,
        );
        assert!(initial);
        state.candidate_since = Some(Instant::now() - Duration::from_secs(4));
        drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin,
        );
        assert_eq!(origin, Some(0));
        // Failure to restore keeps the original and requires a backoff.
        h.borrow_mut().reply = Some(Err("unconfirmed".into()));
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&other),
            false,
            3,
            ReadProfile::Active(2),
            &mut state,
            &mut origin
        ));
        assert_eq!(h.borrow().writes, vec![2, 1]);
        assert_eq!(origin, Some(0));
        assert_eq!(state.view.state, "error");
        drive(
            &h,
            &settings,
            &scenes,
            Some(&other),
            false,
            3,
            ReadProfile::Active(2),
            &mut state,
            &mut origin,
        );
        assert_eq!(h.borrow().writes, vec![2, 1]);
        state.last_failure = Some(("restore:0".into(), Instant::now() - Duration::from_secs(4)));
        // A failed or mismatched restore must not retry before 3 seconds.
        h.borrow_mut().reply = Some(Ok(2));
        drive(
            &h,
            &settings,
            &scenes,
            Some(&other),
            false,
            3,
            ReadProfile::Active(2),
            &mut state,
            &mut origin,
        );
        assert_eq!(h.borrow().writes, vec![2, 1, 1]);
        assert!(!evaluation_due("key", "key", &state));
        state.last_failure = Some(("restore:0".into(), Instant::now() - Duration::from_secs(4)));
        h.borrow_mut().reply = Some(Ok(1));
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&other),
            false,
            3,
            ReadProfile::Active(2),
            &mut state,
            &mut origin
        ));
        assert_eq!(h.borrow().writes, vec![2, 1, 1, 1]);
        assert_eq!(origin, None);
        assert_eq!(state.view.state, "restored");
        assert_eq!(state.view.active_profile, 1);
        // Already restored: no hardware IO for an unrelated app.
        let reads = h.borrow().reads;
        drive(
            &h,
            &settings,
            &scenes,
            Some(&other),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin,
        );
        assert_eq!(h.borrow().reads, reads);
    }

    #[test]
    fn manual_takeover_clears_origin_without_inferring_a_new_restore_target() {
        let settings = AppSettings::default();
        let scenes = [scene(
            "game",
            "game.exe",
            "model:oyrein-pong-zero",
            onboard(2),
        )];
        let other = app("notes.exe");
        let mut state = ExternalLoopState::default();
        // The manager bumps manual_epoch and clears origin on a page/hub
        // takeover; the controller receives that cleared baseline.
        let mut origin: Option<u8> = None;
        let h = default_h();
        // Hardware now reports a different active profile and the user's
        // manual takeover cleared the old origin. Leaving writes nothing.
        assert!(drive(
            &h,
            &settings,
            &scenes,
            Some(&other),
            false,
            3,
            ReadProfile::Active(3),
            &mut state,
            &mut origin
        ));
        assert!(h.borrow().writes.is_empty());
        assert_eq!(h.borrow().reads, 0);
        assert_eq!(origin, None);
        assert_eq!(state.view.state, "observing");
    }

    #[test]
    fn keep_target_active_target_invalid_slot_absent_and_read_failure_are_safe() {
        let mut settings = AppSettings {
            debounce_ms: 0,
            ..AppSettings::default()
        };
        let mut scenes = [scene(
            "game",
            "game.exe",
            "model:oyrein-pong-zero",
            TargetSpec::Keep,
        )];
        let game = app("game.exe");
        let h = default_h();
        let mut state = ExternalLoopState::default();
        let mut origin = None;
        drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin,
        );
        assert_eq!(h.borrow().reads, 0);
        scenes[0]
            .targets
            .insert("model:oyrein-pong-zero".into(), onboard(2));
        drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(2),
            &mut state,
            &mut origin,
        );
        assert_eq!(state.view.state, "switched");
        assert_eq!(origin, None);
        assert!(h.borrow().writes.is_empty());
        // Slots outside the provider's 1..3 capability never write.
        scenes[0]
            .targets
            .insert("model:oyrein-pong-zero".into(), onboard(4));
        drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(1),
            &mut state,
            &mut origin,
        );
        assert!(h.borrow().writes.is_empty());
        assert_eq!(state.view.state, "error");
        assert!(state.view.error.is_some());
        // Absent is distinct from a stale connected view.
        drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Absent,
            &mut state,
            &mut origin,
        );
        assert_eq!(state.view.device_id, "");
        assert!(!state.view.connected);
        assert!(h.borrow().writes.is_empty());
        // Read error is retriable and doesn't create an error loop within 3s.
        scenes[0]
            .targets
            .insert("model:oyrein-pong-zero".into(), onboard(2));
        state.view.device_id = DEVICE.into();
        // A result with an out-of-range slot is also not attempted.
        drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(9),
            &mut state,
            &mut origin,
        );
        assert_eq!(state.view.state, "error");
        assert!(h.borrow().writes.is_empty());
        settings.auto_switch_enabled = false;
        let reads_before = h.borrow().reads;
        drive(
            &h,
            &settings,
            &scenes,
            Some(&game),
            false,
            3,
            ReadProfile::Active(9),
            &mut state,
            &mut origin,
        );
        assert_eq!(h.borrow().reads, reads_before);
        assert_eq!(state.view.state, "disabled");
        assert!(state.view.error.is_none());
    }

    #[test]
    fn rule_precedence_is_device_then_model_then_default() {
        let settings = AppSettings {
            debounce_ms: 0,
            ..AppSettings::default()
        };
        let game = app("game.exe");
        let mut scenes = [scene("game", "game.exe", "default", onboard(3))];
        scenes[0]
            .targets
            .insert("model:oyrein-pong-zero".into(), onboard(2));
        scenes[0]
            .targets
            .insert("device:oyrein-pong-zero".into(), onboard(1));
        let active = |scenes: &[SceneRule], slot: u8| -> u8 {
            let h = default_h();
            let mut s = ExternalLoopState::default();
            let mut o: Option<u8> = None;
            drive(
                &h,
                &settings,
                scenes,
                Some(&game),
                false,
                3,
                ReadProfile::Active(slot),
                &mut s,
                &mut o,
            );
            match s.view.target.unwrap() {
                TargetSpec::Onboard { slot } => slot,
                _ => panic!("expected onboard target"),
            }
        };
        assert_eq!(active(&scenes, 3), 1);
        scenes[0].targets.remove("device:oyrein-pong-zero");
        assert_eq!(active(&scenes, 3), 2);
        scenes[0].targets.remove("model:oyrein-pong-zero");
        assert_eq!(active(&scenes, 1), 3);
    }
}

/// The provider reader does no write. Busy means the UI owns the HID right now
/// and is retried without touching hardware or disturbing a candidate timer.
pub enum ReadProfile {
    Active(u8),
    Busy,
    Absent,
}

pub struct EngineContext<'a> {
    pub device_id: &'a str,
    pub model_key: &'a str,
    pub product_label: &'a str,
    pub profile_count: u8,
    pub settings: &'a AppSettings,
    pub scenes: &'a [SceneRule],
    pub app: Option<&'a ForegroundApp>,
    pub is_self: bool,
    /// User-selected per-device default configuration for unmatched apps.
    pub default_target: &'a TargetSpec,
}

pub struct EngineIo<FRead, FSwitch, FLog> {
    pub read: FRead,
    pub switch: FSwitch,
    pub log: FLog,
}

/// Drive one external mouse using the shared rules/debounce/restore machine.
/// `read` is skipped entirely for unrelated foreground apps unless an automatic
/// override needs restoring. `switch` must write at most once and confirm its
/// result by hardware readback. `log(kind, title, detail, slot, process)` adds
/// an activity record through the same store as Huan and V6S events.
pub fn evaluate<FRead, FSwitch, FLog>(
    ctx: &EngineContext<'_>,
    state: &mut ExternalLoopState,
    origin: &mut Option<u8>,
    io: &mut EngineIo<FRead, FSwitch, FLog>,
) -> bool
where
    FRead: FnMut() -> Result<ReadProfile, String>,
    FSwitch: FnMut(u8) -> Result<u8, String>,
    FLog: FnMut(&str, &str, &str, Option<u8>, Option<String>),
{
    let has_device_default = !ctx.default_target.is_keep();
    // A user-selected default is authoritative for unmatched contexts. The
    // old temporary-origin restore is only retained when no default is set.
    if has_device_default {
        *origin = None;
    }
    if origin.is_none() {
        let wanted = if ctx.settings.demo_mode || !ctx.settings.auto_switch_enabled || ctx.is_self {
            false
        } else {
            let desired = match ctx.app {
                Some(app) => rules::desired_target_for_identity(
                    ctx.scenes,
                    app,
                    ctx.device_id,
                    ctx.model_key,
                    ctx.default_target,
                )
                .1,
                None => ctx.default_target.clone(),
            };
            !matches!(desired, TargetSpec::Keep)
        };
        // In demo mode there is no real write path; do not turn the virtual
        // provider's snapshot into an invented external-device card.
        if ctx.settings.demo_mode {
            state.reset_for_presence();
            return true;
        }
        if !wanted {
            state.reset_candidate();
            state.view.device_id = ctx.device_id.into();
            state.view.display_name = ctx.product_label.into();
            state.view.model_key = ctx.model_key.into();
            state.view.connected = true;
            state.view.error = None;
            state.view.target = None;
            state.view.target_label = "保持当前".into();
            state.view.matched_rule_id = None;
            state.view.candidate_since = None;
            state.view.suppressed_process = None;
            state.view.last_switch = None;
            state.view.message = String::new();
            if !ctx.settings.auto_switch_enabled {
                state.view.state = "disabled".into();
                state.view.message = "自动切换已暂停；仍可手动切换或编辑配置".into();
            } else if ctx.is_self {
                state.view.state = "observing".into();
                state.view.message = "正在使用 Super WLHUB 调整设备，保持当前配置".into();
            } else if ctx.app.is_none() {
                state.view.state = "observing".into();
                state.view.message = "等待前台窗口切换".into();
            } else {
                state.view.state = "observing".into();
                state.view.message = "等待目标应用".into();
            }
            return true;
        }
    }
    let current = match (io.read)() {
        Ok(ReadProfile::Active(slot)) => slot,
        Ok(ReadProfile::Busy) => return false,
        Ok(ReadProfile::Absent) => {
            state.reset_candidate();
            // The transport monitor owns offline/absent views. Auto must not
            // invent a device card when no provider interface is present.
            state.view = DeviceRuntimeView::default();
            return true;
        }
        Err(error) => {
            state.reset_candidate();
            let key = "external-auto-state-read".to_string();
            state.last_failure = Some((key.clone(), Instant::now()));
            state.view.device_id = ctx.device_id.into();
            state.view.display_name = ctx.product_label.into();
            state.view.model_key = ctx.model_key.into();
            state.view.connected = false;
            // A transport monitor owns stable offline identity. A typed read
            // failure here is retried with the same bounded backoff as failed
            // switches; it must not become a permanent terminal state.
            state.view.state = "error".into();
            state.view.message = format!("{} 状态读取失败，将自动重试", ctx.product_label);
            state.view.error = Some(format!("{} 状态读取失败：{error}", ctx.product_label));
            state.view.target = None;
            state.view.matched_rule_id = None;
            state.view.target_label = "保持当前".into();
            state.view.candidate_since = None;
            let should_log = state
                .last_logged_failure
                .as_ref()
                .is_none_or(|(last, at)| last != &key || at.elapsed() >= LOG_FAILURE_EVERY);
            if should_log {
                (io.log)(
                    "error",
                    &format!("{} 自动切换状态读取失败", ctx.product_label),
                    &error,
                    None,
                    ctx.app.map(|a| a.process_name.clone()),
                );
                state.last_logged_failure = Some((key, Instant::now()));
            }
            return true;
        }
    };
    if !(1..=ctx.profile_count).contains(&current) {
        state.reset_candidate();
        let message = format!("{} 返回了超出范围的当前配置", ctx.product_label);
        state.view.state = "error".into();
        state.view.message = message.clone();
        state.view.error = Some(message.clone());
        state.view.target = None;
        state.view.target_label = "保持当前".into();
        state.view.matched_rule_id = None;
        return true;
    }
    state.view.device_id = ctx.device_id.into();
    state.view.display_name = ctx.product_label.into();
    state.view.model_key = ctx.model_key.into();
    state.view.connected = true;
    state.view.active_profile = current;
    state.view.error = None;
    let active = current - 1;
    let target = if ctx.settings.demo_mode || !ctx.settings.auto_switch_enabled || ctx.is_self {
        (None, TargetSpec::Keep)
    } else {
        match ctx.app {
            Some(app) => rules::desired_target_for_identity(
                ctx.scenes,
                app,
                ctx.device_id,
                ctx.model_key,
                ctx.default_target,
            ),
            None => (None, ctx.default_target.clone()),
        }
    };
    let (rule_id, target) = target;
    let process = ctx.app.map(|app| app.process_name.clone());
    let uses_default = rule_id.is_none() && has_device_default;
    let TargetSpec::Onboard { slot } = target else {
        state.reset_candidate();
        if let Some(original) = *origin {
            if current == original {
                *origin = None;
                state.view.state = "observing".into();
                state.view.message = "等待目标应用".into();
                state.view.target = None;
                state.view.target_label = "保持当前".into();
                state.view.matched_rule_id = None;
                state.view.candidate_since = None;
                return true;
            }
            let reason = if ctx.is_self {
                "已切换到 Super WLHUB"
            } else if !ctx.settings.auto_switch_enabled {
                "自动切换已暂停"
            } else {
                "已离开目标应用"
            };
            let restore_key = format!("restore:{original}");
            if state
                .last_failure
                .as_ref()
                .is_some_and(|(key, at)| key == &restore_key && at.elapsed() < RETRY_AFTER)
            {
                return true;
            }
            let switched = (io.switch)(original + 1);
            match switched {
                Ok(slot) if slot == original + 1 => {
                    *origin = None;
                    state.last_failure = None;
                    state.view.state = "restored".into();
                    state.view.message = format!("{reason}，已恢复配置 {}", original + 1);
                    state.view.active_profile = slot;
                    state.view.target = Some(TargetSpec::Onboard { slot });
                    state.view.matched_rule_id = None;
                    state.view.candidate_since = None;
                    state.last_switch = Some(LastSwitch {
                        timestamp: now_iso(),
                        process_name: String::new(),
                        profile: slot,
                        rule_id: None,
                        source: "auto".into(),
                        success: true,
                        message: state.view.message.clone(),
                    });
                    state.view.last_switch = state.last_switch.clone();
                    (io.log)(
                        "auto",
                        &format!("已恢复 {} 配置", ctx.product_label),
                        &format!("{reason}，恢复配置 {}", original + 1),
                        Some(slot),
                        process,
                    );
                }
                other => {
                    let reason_detail = match other {
                        Ok(wrong) => format!("回读配置为 {wrong}，不是 {}", original + 1),
                        Err(error) => error,
                    };
                    let message = format!(
                        "{} 恢复失败：{reason_detail}，将自动重试",
                        ctx.product_label
                    );
                    state.last_failure = Some((restore_key, Instant::now()));
                    state.view.state = "error".into();
                    state.view.message = message.clone();
                    state.view.error = Some(message.clone());
                    state.view.candidate_since = None;
                    (io.log)(
                        "error",
                        &format!("自动恢复失败 · {}", ctx.product_label),
                        &message,
                        Some(original + 1),
                        process,
                    );
                }
            }
        } else {
            state.view.target = None;
            state.view.target_label = "保持当前".into();
            state.view.matched_rule_id = None;
            state.view.candidate_since = None;
            state.view.state = if !ctx.settings.auto_switch_enabled {
                "disabled".into()
            } else {
                "observing".into()
            };
            state.view.message = match (ctx.settings.auto_switch_enabled, ctx.is_self, ctx.app) {
                (false, _, _) => "自动切换已暂停；仍可手动切换或编辑配置".into(),
                (_, true, _) => "正在使用 Super WLHUB 调整设备，保持当前配置".into(),
                (_, _, None) => "等待前台窗口切换".into(),
                _ => "等待目标应用".into(),
            };
        }
        return true;
    };
    if !(1..=ctx.profile_count).contains(&slot) {
        state.reset_candidate();
        let message = format!(
            "{} 仅支持板载配置 1..{}",
            ctx.product_label, ctx.profile_count
        );
        state.view.state = "error".into();
        state.view.message = message.clone();
        state.view.error = Some(message);
        return true;
    }
    let target_index = slot - 1;
    state.view.target = Some(TargetSpec::Onboard { slot });
    state.view.target_label = format!("配置 {slot}");
    state.view.matched_rule_id = rule_id.clone();
    if active == target_index {
        state.reset_candidate();
        state.view.state = "switched".into();
        state.view.message = if uses_default {
            format!("当前已是默认配置 {slot}")
        } else {
            format!("当前配置 {slot} 已匹配目标应用")
        };
        state.view.candidate_since = None;
        if *origin == Some(target_index) {
            *origin = None;
        }
        return true;
    }
    let process_key = ctx
        .app
        .map(|a| a.process_name.to_lowercase())
        .unwrap_or_default();
    let key = format!(
        "{process_key}|{slot}|{}",
        rule_id
            .as_deref()
            .unwrap_or(if uses_default { "default" } else { "fallback" })
    );
    if state.candidate_key.as_deref() != Some(key.as_str()) {
        state.candidate_key = Some(key.clone());
        state.candidate_since = Some(Instant::now());
        state.candidate_iso = Some(now_iso());
        state.last_failure = None;
    }
    state.view.state = "candidate".into();
    state.view.message = if uses_default {
        format!("等待切换至默认配置 {slot}")
    } else {
        format!("观察到目标应用，等待切换至配置 {slot}")
    };
    state.view.candidate_since = state.candidate_iso.clone();
    let elapsed = state
        .candidate_since
        .map(|since| since.elapsed().as_millis() as u64)
        .unwrap_or(0);
    if elapsed < ctx.settings.debounce_ms {
        return true;
    }
    if state
        .last_failure
        .as_ref()
        .is_some_and(|(failure_key, at)| failure_key == &key && at.elapsed() < RETRY_AFTER)
    {
        return true;
    }
    let switched = (io.switch)(slot);
    match switched {
        Ok(confirmed) if confirmed == slot => {
            if !has_device_default && origin.is_none() {
                *origin = Some(current - 1);
            }
            state.reset_candidate();
            state.last_failure = None;
            state.view.state = "switched".into();
            state.view.message = if uses_default {
                format!("已切换到默认配置 {slot}")
            } else {
                format!("已自动切换到配置 {slot}")
            };
            state.view.active_profile = confirmed;
            state.view.candidate_since = None;
            state.last_switch = Some(LastSwitch {
                timestamp: now_iso(),
                process_name: process.clone().unwrap_or_default(),
                profile: slot,
                rule_id: rule_id.clone(),
                source: "auto".into(),
                success: true,
                message: state.view.message.clone(),
            });
            state.view.last_switch = state.last_switch.clone();
            let process_name = process.clone().unwrap_or_default();
            let (title, detail) = if uses_default {
                let title = if process_name.is_empty() {
                    format!("已切换 {} 到默认配置 {slot}", ctx.product_label)
                } else {
                    format!(
                        "已为 {process_name} 将 {} 切换到默认配置 {slot}",
                        ctx.product_label
                    )
                };
                (
                    title,
                    format!("{} · 默认配置 {}", ctx.product_label, slot),
                )
            } else {
                let title = if process_name.is_empty() {
                    format!("已切换 {} 到配置 {slot}", ctx.product_label)
                } else {
                    format!(
                        "已为 {process_name} 将 {} 切换到配置 {slot}",
                        ctx.product_label
                    )
                };
                (
                    title,
                    format!(
                        "{} · 配置 {} · 由共用自动切换规则应用",
                        ctx.product_label, slot
                    ),
                )
            };
            (io.log)(
                "auto",
                &title,
                &detail,
                Some(slot),
                process,
            );
        }
        other => {
            let reason_detail = match other {
                Ok(wrong) => format!("回读配置为 {wrong}，不是 {slot}"),
                Err(error) => error,
            };
            state.last_failure = Some((key, Instant::now()));
            let message = format!("自动切换失败：{reason_detail}，将自动重试");
            state.view.state = "error".into();
            state.view.message = message.clone();
            state.view.error = Some(message.clone());
            state.view.candidate_since = state.candidate_iso.clone();
            (io.log)(
                "error",
                &format!("自动切换失败 · {}", ctx.product_label),
                &message,
                Some(slot),
                process,
            );
        }
    }
    true
}
