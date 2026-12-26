use std::sync::Arc;

use audie_inplace::Upkeep;
use audie_inplace::chromium::{Family, IDLE_RELEASE, RELEASE_ATTEMPTS, RELEASE_GRACE};

use super::fake::{APP, Fake};
use crate::host::Host;
use crate::modes::{ModeUpkeep, Modes};

fn on() -> (Fake, Arc<Modes<Fake>>, ModeUpkeep<Fake>) {
    let fake = Fake::page("um", 0..2);
    let modes = Arc::new(Modes::new(fake.clone()));
    modes.request(APP, Family::Browser);
    let upkeep = ModeUpkeep(Arc::clone(&modes));
    (fake, modes, upkeep)
}

#[test]
fn a_mode_goes_off_a_moment_after_the_reading() {
    let (fake, _, mut upkeep) = on();
    let start = fake.now();
    assert_eq!(upkeep.idle(start), Some(start + IDLE_RELEASE));
    upkeep.reading_ended();
    assert_eq!(upkeep.idle(start), Some(start + RELEASE_GRACE));
    assert_eq!(fake.world().told, [true]);
    assert_eq!(upkeep.idle(start + RELEASE_GRACE), None);
    assert_eq!(fake.world().told, [true, false]);
}

#[test]
fn an_app_that_does_not_take_it_is_told_a_few_times() {
    let (fake, _, mut upkeep) = on();
    upkeep.reading_ended();
    fake.world().obeys = false;
    let mut due = Some(fake.now() + RELEASE_GRACE);
    let mut tries = 0;
    while let Some(now) = due {
        due = upkeep.idle(now);
        tries += 1;
    }
    assert_eq!(tries, RELEASE_ATTEMPTS);
    assert_eq!(fake.world().told.len(), 1 + RELEASE_ATTEMPTS as usize);
}

#[test]
fn stopping_turns_the_mode_off_for_good() {
    let (fake, modes, mut upkeep) = on();
    upkeep.stop();
    assert_eq!(fake.world().told, [true, false]);
    // A lookup that was still running has nobody left to undo what it changes.
    modes.request(APP, Family::Browser);
    assert_eq!(fake.world().told, [true, false]);
}

#[test]
fn a_mode_someone_else_turned_on_is_left_on() {
    let fake = Fake::page("um", 0..2);
    fake.world().mode = Some(true);
    let modes = Arc::new(Modes::new(fake.clone()));
    modes.request(APP, Family::Browser);
    ModeUpkeep(modes).stop();
    assert!(fake.world().told.is_empty());
}
