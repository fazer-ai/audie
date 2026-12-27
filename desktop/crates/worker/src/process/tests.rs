//! The rules of the conversation, over a worker that follows a script and a clock moved by it.

use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::*;

const LIMITS: Limits = Limits {
    opening: Duration::from_secs(10),
    cancel_grace: Duration::from_secs(1),
    idle: Duration::from_secs(60),
};

/// What a scripted worker does next.
enum Step {
    Say(FromWorker, &'static [u8]),
    Quiet(Duration),
    /// The computer sleeps, on a system whose clock goes on.
    Sleep(Duration),
    /// Says nothing until a cancel is sent to it.
    UntilCancelled,
    Garbage,
    Die,
}

use Step::{Die, Garbage, Quiet, Say, Sleep, UntilCancelled};

#[derive(Default)]
struct World {
    scripts: VecDeque<Vec<Step>>,
    passed: Duration,
    log: Vec<String>,
}

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<World>>);

impl Shared {
    fn with(scripts: impl IntoIterator<Item = Vec<Step>>) -> Self {
        let shared = Self::default();
        shared.0.lock().unwrap().scripts.extend(scripts);
        shared
    }

    fn supervisor(&self) -> Supervisor {
        let (start, world) = (Instant::now(), self.clone());
        let now: Now = Arc::new(move || start + world.0.lock().unwrap().passed);
        let opening = Message::new(&"open", vec![]).unwrap();
        Supervisor::new(Box::new(self.clone()), LIMITS, now, opening)
    }

    fn pass(&self, time: Duration) {
        self.0.lock().unwrap().passed += time;
    }

    fn note(&self, line: impl Into<String>) {
        self.0.lock().unwrap().log.push(line.into());
    }

    fn log(&self) -> String {
        self.0.lock().unwrap().log.join(", ")
    }
}

impl Launcher for Shared {
    fn launch(&mut self) -> Result<Box<dyn Link>, WorkerError> {
        self.note("start");
        let script = self.0.lock().unwrap().scripts.pop_front().unwrap();
        Ok(Box::new(Scripted {
            script: script.into(),
            cancelled: false,
            world: self.clone(),
        }))
    }

    fn build(&self) -> &str {
        "1"
    }
}

struct Scripted {
    script: VecDeque<Step>,
    cancelled: bool,
    world: Shared,
}

impl Link for Scripted {
    fn send(&mut self, envelope: &ToWorker, _: &[u8]) -> Result<(), WorkerError> {
        self.world.note(match envelope {
            ToWorker::Job { id, payload } => format!("job {id} {payload}"),
            ToWorker::Cancel { id } => {
                self.cancelled = true;
                format!("cancel {id}")
            }
        });
        Ok(())
    }

    fn receive(&mut self, patience: Duration) -> Received {
        // Between two jobs a worker has nothing to say, but it may be dead.
        if patience.is_zero() && !matches!(self.script.front(), Some(Die)) {
            return Received::Nothing;
        }
        match self.script.pop_front() {
            Some(Say(message, body)) => return Received::Message(message, body.to_vec()),
            Some(Garbage) => return Received::Garbled("text".into()),
            Some(Die) => return Received::Ended("signal 6".into()),
            Some(Quiet(left)) => {
                if left > patience {
                    self.script.push_front(Quiet(left - patience));
                }
            }
            Some(Sleep(time)) => self.world.pass(time),
            Some(UntilCancelled) if self.cancelled => return self.receive(patience),
            Some(UntilCancelled) => self.script.push_front(UntilCancelled),
            None => {}
        }
        self.world.pass(patience);
        Received::Nothing
    }

    fn kill(&mut self) {
        self.world.note("kill");
    }
}

impl Drop for Scripted {
    fn drop(&mut self) {
        self.world.note("gone");
    }
}

fn ready() -> Step {
    let build = "1".into();
    Say(FromWorker::Ready { build }, &[])
}

fn part(id: u64, payload: Value) -> Step {
    Say(FromWorker::Part { id, payload }, b"sound")
}

fn end(id: u64) -> Step {
    let payload = json!("done");
    Say(FromWorker::End { id, payload }, b"last")
}

/// A worker that opened, and then does this.
fn opened(then: impl IntoIterator<Item = Step>) -> Vec<Step> {
    let mut script = vec![ready(), end(0)];
    script.extend(then);
    script
}

fn run(
    supervisor: &mut Supervisor,
    on_part: &mut dyn FnMut(Message) -> ControlFlow<()>,
) -> Result<Message, WorkerError> {
    supervisor.run(Job {
        message: &Message::new(&"work", vec![]).unwrap(),
        deadline: Duration::from_secs(5),
        cancelled: &|| false,
        on_part,
    })
}

fn run_quietly(supervisor: &mut Supervisor) -> Result<Message, WorkerError> {
    run(supervisor, &mut |_| ControlFlow::Continue(()))
}

#[test]
fn a_job_streams_its_parts_and_ends() {
    let world = Shared::with([opened([part(1, json!(1)), part(1, json!(2)), end(1)])]);
    let mut parts = vec![];
    let last = run(&mut world.supervisor(), &mut |part| {
        parts.push((part.read::<u8>().unwrap(), part.into_body()));
        ControlFlow::Continue(())
    })
    .unwrap();
    assert_eq!(parts, [(1, b"sound".to_vec()), (2, b"sound".to_vec())]);
    assert_eq!(last.read::<String>().unwrap(), "done");
    assert_eq!(last.body(), b"last");
    assert_eq!(world.log(), r#"start, job 0 "open", job 1 "work", gone"#);
}

#[test]
fn a_crash_ends_the_job_and_the_next_one_starts_another_worker() {
    let world = Shared::with([opened([Die]), opened([end(1)])]);
    let mut supervisor = world.supervisor();
    let error = run_quietly(&mut supervisor).unwrap_err();
    assert_eq!(
        error,
        WorkerError::Crashed {
            detail: "signal 6".into()
        }
    );
    run_quietly(&mut supervisor).unwrap();
    assert_eq!(
        world.log(),
        r#"start, job 0 "open", job 1 "work", kill, gone, start, job 0 "open", job 1 "work""#
    );
}

#[test]
fn a_worker_that_died_between_jobs_is_replaced_without_an_error() {
    let world = Shared::with([opened([end(1), Die]), opened([end(1)])]);
    let mut supervisor = world.supervisor();
    run_quietly(&mut supervisor).unwrap();
    run_quietly(&mut supervisor).unwrap();
}

#[test]
fn silence_past_the_deadline_is_a_hang() {
    let world = Shared::with([opened([Quiet(Duration::from_secs(60))])]);
    let mut supervisor = world.supervisor();
    let error = run_quietly(&mut supervisor).unwrap_err();
    assert_eq!(
        error,
        WorkerError::Hung {
            after: Duration::from_secs(5)
        }
    );
    assert_eq!(world.0.lock().unwrap().passed, Duration::from_secs(5));
    assert!(world.log().ends_with("kill"), "{}", world.log());
}

#[test]
fn the_deadline_does_not_count_the_time_the_caller_takes() {
    let world = Shared::with([opened([
        part(1, json!(1)),
        Quiet(Duration::from_secs(3)),
        end(1),
    ])]);
    // A person who pauses the reading for an hour.
    run(&mut world.supervisor(), &mut |_| {
        world.pass(Duration::from_secs(3600));
        ControlFlow::Continue(())
    })
    .unwrap();
}

#[test]
fn a_computer_that_slept_is_not_a_hang() {
    let night = Sleep(Duration::from_secs(8 * 3600));
    let world = Shared::with([opened([night, end(1)])]);
    run_quietly(&mut world.supervisor()).unwrap();
}

#[test]
fn a_cancelled_job_that_stops_keeps_its_worker() {
    let world = Shared::with([opened([
        part(1, json!(1)),
        UntilCancelled,
        part(1, json!(2)),
        end(1),
        end(2),
    ])]);
    let mut supervisor = world.supervisor();
    let mut parts = 0;
    let stopped = run(&mut supervisor, &mut |_| {
        parts += 1;
        ControlFlow::Break(())
    });
    assert_eq!(stopped, Err(WorkerError::Cancelled));
    assert_eq!(parts, 1, "nothing is handed over after the cancel");
    run_quietly(&mut supervisor).unwrap();
    assert_eq!(
        world.log(),
        r#"start, job 0 "open", job 1 "work", cancel 1, job 2 "work""#
    );
}

#[test]
fn a_cancelled_job_that_goes_on_is_killed_after_the_grace() {
    let world = Shared::with([opened([Quiet(Duration::from_secs(60))])]);
    let mut supervisor = world.supervisor();
    let asked = {
        let world = world.clone();
        move || world.0.lock().unwrap().passed >= Duration::from_secs(2)
    };
    let result = supervisor.run(Job {
        message: &Message::new(&"work", vec![]).unwrap(),
        deadline: Duration::from_secs(5),
        cancelled: &asked,
        on_part: &mut |_| ControlFlow::Continue(()),
    });
    assert_eq!(result, Err(WorkerError::Cancelled));
    assert_eq!(world.0.lock().unwrap().passed, Duration::from_secs(3));
    assert!(world.log().ends_with("cancel 1, kill"), "{}", world.log());
}

#[test]
fn cancelling_while_it_opens_does_not_lose_the_opening() {
    let world = Shared::with([vec![Quiet(Duration::from_secs(1)), ready(), end(0)]]);
    let mut supervisor = world.supervisor();
    assert_eq!(supervisor.open(&|| true), Err(WorkerError::Cancelled));
    supervisor.open(&|| false).unwrap();
    assert_eq!(world.log(), r#"start, job 0 "open""#);
}

#[test]
fn preparing_does_not_wait() {
    let world = Shared::with([opened([])]);
    let mut supervisor = world.supervisor();
    supervisor.prepare().unwrap();
    assert_eq!(world.0.lock().unwrap().passed, Duration::ZERO);
    assert_eq!(world.log(), r#"start, job 0 "open""#);
}

#[test]
fn garbage_and_answers_to_nobody_lose_the_worker() {
    for wrong in [Garbage, end(7), part(0, json!(1)), ready()] {
        let world = Shared::with([opened([wrong])]);
        let mut supervisor = world.supervisor();
        let error = run_quietly(&mut supervisor).unwrap_err();
        assert!(matches!(error, WorkerError::Garbled { .. }), "{error}");
        assert!(world.log().ends_with("kill"));
    }
}

#[test]
fn a_worker_of_another_build_is_refused() {
    let build = "2".into();
    let world = Shared::with([vec![Say(FromWorker::Ready { build }, &[]), end(0)]]);
    let error = world.supervisor().open(&|| false).unwrap_err();
    let (expected, found) = ("1".into(), "2".into());
    assert_eq!(error, WorkerError::WrongBuild { expected, found });
}

#[test]
fn an_idle_worker_ends_after_the_limit_since_its_last_use() {
    let world = Shared::with([opened([Quiet(Duration::from_secs(1)), end(1)]), opened([])]);
    let mut supervisor = world.supervisor();
    assert!(!supervisor.end_if_idle(), "there is none");
    world.pass(Duration::from_secs(100));
    supervisor.open(&|| false).unwrap();
    world.pass(Duration::from_secs(59));
    run_quietly(&mut supervisor).unwrap();
    world.pass(Duration::from_secs(59));
    assert!(!supervisor.end_if_idle());
    world.pass(Duration::from_secs(1));
    assert!(supervisor.end_if_idle());
    supervisor.open(&|| false).unwrap();
}

#[test]
fn no_message_prints_its_bytes() {
    let message = Message::new(&"voice", b"minha senha".to_vec()).unwrap();
    assert_eq!(format!("{message:?}"), "Message(11 bytes)");
}
