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
