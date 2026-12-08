#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use brick_command::{Command, CommandBus, CommandError, CommandRecord, Observer};

struct Add(i64, i64);
impl Command for Add {
    const NAME: &'static str = "test.math.add";
    type Output = i64;
}

struct Divide(i64, i64);
impl Command for Divide {
    const NAME: &'static str = "test.math.divide";
    type Output = i64;
}

struct AddAgain;
impl Command for AddAgain {
    const NAME: &'static str = "test.math.add";
    type Output = ();
}

fn bus() -> CommandBus {
    let mut bus = CommandBus::new();
    bus.register(|Add(a, b): Add| Ok(a + b)).unwrap();
    bus.register(|Divide(a, b): Divide| {
        a.checked_div(b)
            .ok_or_else(|| CommandError::invalid::<Divide>("divisor is zero"))
    })
    .unwrap();
    bus
}

#[derive(Default)]
struct Recorder(Mutex<Vec<CommandRecord>>);
impl Observer for Recorder {
    fn observe(&self, record: &CommandRecord) {
        self.0.lock().unwrap().push(record.clone());
    }
}

#[test]
fn dispatch_routes_each_command_to_its_own_handler() {
    let bus = bus();
    assert_eq!(bus.dispatch(Add(2, 3)).unwrap(), 5);
    assert_eq!(bus.dispatch(Divide(9, 3)).unwrap(), 3);
}

#[test]
fn unregistered_command_is_an_error_not_a_panic() {
    let bus = CommandBus::new();
    assert_eq!(bus.dispatch(Add(1, 1)), Err(CommandError::NoHandler(Add::NAME)));
}

#[test]
fn a_second_handler_for_the_same_command_or_name_is_refused() {
    let mut bus = bus();
    assert_eq!(
        bus.register(|_: Add| Ok(0)),
        Err(CommandError::AlreadyRegistered(Add::NAME))
    );
    assert_eq!(
        bus.register(|_: AddAgain| Ok(())),
        Err(CommandError::AlreadyRegistered(AddAgain::NAME))
    );
    assert_eq!(bus.dispatch(Add(1, 1)).unwrap(), 2);
}

#[test]
fn observers_see_every_dispatch_with_its_outcome() {
    let mut bus = bus();
    let recorder = Arc::new(Recorder::default());
    bus.observe(recorder.clone());
    let _ = bus.dispatch(Add(1, 2));
    let _ = bus.dispatch(Divide(1, 0));
    let records = recorder.0.lock().unwrap().clone();
    assert_eq!(
        records,
        vec![
            CommandRecord {
                name: Add::NAME,
                succeeded: true
            },
            CommandRecord {
                name: Divide::NAME,
                succeeded: false
            },
        ]
    );
}

mod jobs {
    use std::sync::{Arc, Mutex};

    use brick_command::{
        CancelToken, Command, CommandBus, CommandError, JobContext, JobRegistry, Progress, ProgressSink,
    };

    struct CountTo {
        limit: u64,
        job: JobContext,
    }
    impl Command for CountTo {
        const NAME: &'static str = "test.job.count";
        type Output = u64;
    }

    fn count_to(command: CountTo) -> Result<u64, CommandError> {
        let mut done = 0;
        while done < command.limit {
            command.job.advance::<CountTo>(done, Some(command.limit))?;
            done += 1;
        }
        command.job.advance::<CountTo>(done, Some(command.limit))?;
        Ok(done)
    }

    #[derive(Default)]
    struct Collect(Mutex<Vec<Progress>>);
    impl Collect {
        fn seen(&self) -> Vec<Progress> {
            self.0.lock().unwrap().clone()
        }
    }

    fn collector() -> (Arc<Collect>, Arc<dyn ProgressSink>) {
        let collect = Arc::new(Collect::default());
        let sink = collect.clone();
        (collect, Arc::new(move |progress| sink.0.lock().unwrap().push(progress)))
    }

    fn bus() -> CommandBus {
        let mut bus = CommandBus::new();
        bus.register(count_to).unwrap();
        bus
    }

    #[test]
    fn progress_rises_monotonically_and_ends_complete() {
        let registry = JobRegistry::new();
        let (seen, sink) = collector();
        let job = registry.begin(sink);
        assert_eq!(
            bus()
                .dispatch(CountTo {
                    limit: 50,
                    job: job.context()
                })
                .unwrap(),
            50
        );
        let seen = seen.seen();
        assert!(seen.iter().all(|progress| progress.job == job.id()));
        assert!(seen.windows(2).all(|pair| pair[0].done < pair[1].done));
        assert!(seen.last().unwrap().is_complete());
        assert_eq!(seen.last().unwrap().fraction(), Some(1.0));
    }

    #[test]
    fn a_long_job_reports_at_most_one_update_per_thousandth() {
        let (seen, sink) = collector();
        let job = JobRegistry::new().begin(sink);
        bus()
            .dispatch(CountTo {
                limit: 100_000,
                job: job.context(),
            })
            .unwrap();
        let count = seen.seen().len();
        assert!(count <= 1001, "{count} updates for 1000 visible steps");
        assert!(count > 1);
    }

    #[test]
    fn cancelling_through_the_registry_stops_the_job_with_a_typed_error() {
        let registry = JobRegistry::new();
        let watcher = registry.clone();
        let cancelled_at = Arc::new(Mutex::new(None));
        let mark = cancelled_at.clone();
        let job = registry.begin(Arc::new(move |progress: Progress| {
            if progress.done == 10 {
                watcher.cancel(progress.job);
                *mark.lock().unwrap() = Some(progress.done);
            }
        }));
        let result = bus().dispatch(CountTo {
            limit: 1000,
            job: job.context(),
        });
        assert_eq!(result, Err(CommandError::Cancelled(CountTo::NAME)));
        assert_eq!(*cancelled_at.lock().unwrap(), Some(10));
    }

    #[test]
    fn a_finished_job_leaves_the_registry_and_can_no_longer_be_cancelled() {
        let registry = JobRegistry::new();
        let (_, sink) = collector();
        let job = registry.begin(sink);
        let id = job.id();
        assert_eq!(registry.running(), vec![id]);
        drop(job);
        assert!(registry.running().is_empty());
        assert!(!registry.cancel(id));
    }

    #[test]
    fn concurrent_jobs_get_distinct_ids_and_cancel_independently() {
        let registry = JobRegistry::new();
        let (_, sink) = collector();
        let first = registry.begin(sink.clone());
        let second = registry.begin(sink);
        assert_ne!(first.id(), second.id());
        assert!(registry.cancel(first.id()));
        assert!(first.context().is_cancelled());
        assert!(!second.context().is_cancelled());
    }

    #[test]
    fn a_cancelled_token_fails_before_any_progress_is_reported() {
        let (seen, sink) = collector();
        let token = CancelToken::new();
        token.cancel();
        let job = JobContext::new(brick_command::JobId::from_value(7), token, sink);
        let result = bus().dispatch(CountTo { limit: 5, job });
        assert_eq!(result, Err(CommandError::Cancelled(CountTo::NAME)));
        assert!(seen.seen().is_empty());
    }

    #[test]
    fn unknown_totals_have_no_fraction_and_never_count_as_complete() {
        let progress = Progress {
            job: brick_command::JobId::from_value(1),
            done: 5,
            total: None,
        };
        assert_eq!(progress.fraction(), None);
        assert!(!progress.is_complete());
        let empty = Progress {
            total: Some(0),
            done: 0,
            ..progress
        };
        assert_eq!(empty.fraction(), None);
    }
}
