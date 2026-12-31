#![allow(clippy::expect_used, reason = "a test stops at the first surprise")]

use std::sync::mpsc::{Receiver, Sender, channel};

use audie_session::{DictationEffect, ReadingEffect, RunId};

use super::*;

const PATIENCE: Duration = Duration::from_secs(10);

struct Spy(Sender<Effect>);

impl DictationDriver for Spy {
    fn run(&mut self, effect: DictationEffect) {
        self.0.send(effect.into()).expect("the test listens");
    }
}

impl ReadingDriver for Spy {
    fn run(&mut self, effect: ReadingEffect) {
        self.0.send(effect.into()).expect("the test listens");
    }
}

struct Rig {
    coordinator: Coordinator,
    effects: Receiver<Effect>,
    snapshots: Receiver<AppStatus>,
}

fn rig() -> Rig {
    let (to_effects, effects) = channel();
    let (to_snapshots, snapshots) = channel();
    let coordinator = Coordinator::start(
        Box::new(move |status| drop(to_snapshots.send(status.clone()))),
        |_| Ok((Spy(to_effects.clone()), Spy(to_effects))),
    )
    .expect("the session thread starts");
    Rig {
        coordinator,
        effects,
        snapshots,
    }
}

impl Rig {
    fn next_effect(&self) -> Effect {
        self.effects.recv_timeout(PATIENCE).expect("an effect")
    }

    fn wait_for(&self, wanted: impl Fn(&AppStatus) -> bool) -> AppStatus {
        loop {
            let status = self.snapshots.recv_timeout(PATIENCE).expect("a snapshot");
            if wanted(&status) {
                return status;
            }
        }
    }

    fn reading_run(&self) -> RunId {
        match self.next_effect() {
            Effect::Reading(ReadingEffect::StartReading(run)) => Some(run),
            _ => None,
        }
        .expect("a reading starts")
    }
}

#[test]
fn a_reading_goes_from_the_trigger_to_the_end() {
    let rig = rig();
    let handle = rig.coordinator.handle();
    handle.trigger(Trigger::Read);
    let run = rig.reading_run();
    rig.wait_for(|s| {
        s.activity
            == Activity::Reading {
                speaking: false,
                paused: false,
            }
    });
    handle.reporter().report(Event::SpeechStarted(run));
    rig.wait_for(|s| matches!(s.activity, Activity::Reading { speaking: true, .. }));
    handle.reporter().report(Event::SpeechFinished(run));
    rig.wait_for(|s| s.activity == Activity::Idle);
    assert_eq!(handle.status().activity, Activity::Idle);
}

#[test]
fn dictation_starts_switched_off() {
    let rig = rig();
    rig.coordinator.handle().trigger(Trigger::Dictate);
    let status = rig.wait_for(|s| s.notice.is_some());
    assert_eq!(status.notice.expect("a notice").code, "dictation_off");
    assert!(rig.effects.try_recv().is_err());
}

#[test]
fn a_failure_reaches_the_ui_with_its_cause_and_the_next_activity_clears_it() {
    let rig = rig();
    let handle = rig.coordinator.handle();
    handle.trigger(Trigger::Read);
    let run = rig.reading_run();
    handle
        .reporter()
        .speech_failed(run, AppError::new("no_selection").with("app", "Preview"));
    let notice = rig
        .wait_for(|s| s.notice.is_some())
        .notice
        .expect("a notice");
    assert_eq!(notice.code, "speech_failed");
    assert_eq!(notice.error.expect("a cause").params["app"], "Preview");

    handle.trigger(Trigger::Read);
    rig.wait_for(|s| s.notice.is_none() && s.activity != Activity::Idle);
}

/// Push to talk ends 50 ms after the release, and nothing else arrives in between.
#[test]
fn the_thread_wakes_by_itself_for_what_is_due() {
    let rig = rig();
    let handle = rig.coordinator.handle();
    handle.set_dictation(Some(audie_contract::Activation::PushToTalk));
    handle.key(Shortcut::Dictate, true);
    handle.key(Shortcut::Dictate, false);
    assert!(matches!(
        rig.next_effect(),
        Effect::Dictation(DictationEffect::StartRecording(_))
    ));
    assert!(matches!(
        rig.next_effect(),
        Effect::Dictation(DictationEffect::StopRecording(_))
    ));
}

#[test]
fn quitting_stops_the_reading_before_the_thread_ends() {
    let rig = rig();
    rig.coordinator.handle().trigger(Trigger::Read);
    let run = rig.reading_run();
    drop(rig.coordinator);
    assert_eq!(
        rig.effects.recv_timeout(PATIENCE).expect("an effect"),
        Effect::Reading(ReadingEffect::StopReading(run))
    );
}

#[test]
fn the_ui_hears_only_about_changes() {
    let rig = rig();
    let handle = rig.coordinator.handle();
    handle.dismiss_notice();
    handle.dismiss_notice();
    let allowed = Permissions {
        shortcuts: audie_contract::Access::NotNeeded,
        support: audie_contract::Access::NotNeeded,
        accessibility: audie_contract::Access::Full,
        microphone: audie_contract::Access::NotAsked,
        screen: audie_contract::Access::Denied,
    };
    handle.set_permissions(allowed);
    let first = rig.snapshots.recv_timeout(PATIENCE).expect("a snapshot");
    assert_eq!(first.permissions, allowed);
}

#[test]
fn the_same_notice_again_is_news() {
    let rig = rig();
    let reporter = rig.coordinator.handle().reporter();
    let refuse = || reporter.notice("dictation_off", AppError::new("intel_on_apple"));
    refuse();
    rig.wait_for(|s| s.notice.is_some());
    refuse();
    rig.wait_for(|s| s.notice.is_none());
    rig.wait_for(|s| s.notice.is_some());
}
