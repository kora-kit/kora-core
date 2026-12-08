#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use brick_engine::{
    Command, CommandError, CommandRecord, Engine, EngineError, GetEngineInfo, GetSetting, Observer, PutSetting,
    StorageKey,
};

fn key() -> StorageKey {
    StorageKey::from_bytes(&[3; 32]).unwrap()
}

struct Count;
impl Command for Count {
    const NAME: &'static str = "test.settings.count";
    type Output = i64;
}

#[derive(Default)]
struct Names(Mutex<Vec<&'static str>>);
impl Observer for Names {
    fn observe(&self, record: &CommandRecord) {
        self.0.lock().unwrap().push(record.name);
    }
}

#[test]
fn settings_written_through_commands_are_read_back_after_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("engine.db");
    let engine = Engine::builder().open(&path, &key()).unwrap();
    engine
        .dispatch(PutSetting {
            key: "unit".into(),
            value: b"metric".to_vec(),
        })
        .unwrap();
    drop(engine);
    let engine = Engine::builder().open(&path, &key()).unwrap();
    let value = engine.dispatch(GetSetting { key: "unit".into() }).unwrap();
    assert_eq!(value.as_deref(), Some(&b"metric"[..]));
}

#[test]
fn invalid_setting_input_is_rejected_without_touching_the_store() {
    let engine = Engine::builder().open_in_memory(&key()).unwrap();
    let error = engine
        .dispatch(PutSetting {
            key: String::new(),
            value: vec![1],
        })
        .unwrap_err();
    assert_eq!(error.code(), "command.invalid_input");
    let too_big = engine.dispatch(PutSetting {
        key: "k".into(),
        value: vec![0; (1 << 20) + 1],
    });
    assert!(too_big.is_err());
    assert_eq!(engine.dispatch(GetSetting { key: "k".into() }).unwrap(), None);
}

#[test]
fn app_commands_share_the_store_and_appear_in_the_command_list() {
    let names = Arc::new(Names::default());
    let engine = Engine::builder()
        .commands(|bus, store| {
            let store = store.clone();
            bus.register(move |_: Count| {
                store.command::<Count, _>(|s| {
                    Ok(s.connection()
                        .query_row("SELECT count(*) FROM brick_settings;", [], |r| r.get(0))?)
                })
            })
        })
        .observer(names.clone())
        .open_in_memory(&key())
        .unwrap();
    engine
        .dispatch(PutSetting {
            key: "a".into(),
            value: vec![1],
        })
        .unwrap();
    assert_eq!(engine.dispatch(Count).unwrap(), 1);
    assert!(engine.command_names().contains(&Count::NAME));
    assert_eq!(*names.0.lock().unwrap(), vec![PutSetting::NAME, Count::NAME]);
}

#[test]
fn an_app_registering_a_core_command_name_fails_to_start() {
    struct Shadow;
    impl Command for Shadow {
        const NAME: &'static str = "core.settings.get";
        type Output = ();
    }
    let result = Engine::builder()
        .commands(|bus, _| bus.register(|_: Shadow| Ok(())))
        .open_in_memory(&key());
    assert!(matches!(
        result,
        Err(EngineError::Command(CommandError::AlreadyRegistered(
            "core.settings.get"
        )))
    ));
}

#[test]
fn engine_info_reports_the_applied_core_schema() {
    let engine = Engine::builder().open_in_memory(&key()).unwrap();
    assert!(engine.dispatch(GetEngineInfo).unwrap().schema_version >= 1);
}

#[test]
fn an_export_reads_back_as_written() {
    let payload = serde_json::json!({ "pages": 3, "ratio": brick_engine::finite_number("ratio", 0.5).unwrap() });
    let envelope = brick_engine::ExportEnvelope::new("test.kind", payload);
    let read = brick_engine::ExportEnvelope::from_json(&envelope.to_json().unwrap()).unwrap();
    assert_eq!(read, envelope);
}

#[test]
fn an_export_from_a_newer_schema_is_refused_and_names_its_writer() {
    let mut envelope = brick_engine::ExportEnvelope::new("test.kind", serde_json::Value::Null);
    envelope.schema_version = brick_engine::EXPORT_SCHEMA_VERSION + 1;
    envelope.writer = "brick-engine 9.9.9".into();
    let mut value = serde_json::to_value(&envelope).unwrap();
    value["field_from_the_future"] = serde_json::json!([1, 2, 3]);
    let error = brick_engine::ExportEnvelope::from_json(&value.to_string()).unwrap_err();
    assert!(error.to_string().contains("brick-engine 9.9.9"));
    assert!(matches!(error, brick_engine::ExportError::TooNew { .. }));
}

#[test]
fn numbers_that_json_cannot_hold_are_refused_instead_of_becoming_null() {
    assert!(brick_engine::finite_number("width", f64::NAN).is_err());
    assert!(brick_engine::finite_number("width", f64::INFINITY).is_err());
}

#[test]
fn a_running_job_is_cancelled_through_the_core_command_and_unknown_jobs_are_reported() {
    let engine = Engine::builder().open_in_memory(&key()).unwrap();
    let job = engine.begin_job(Arc::new(|_: brick_engine::Progress| {}));
    let context = job.context();
    assert!(
        engine
            .dispatch(brick_engine::CancelJob { job: job.id().value() })
            .unwrap()
    );
    assert_eq!(
        context
            .check::<GetEngineInfo>()
            .map_err(EngineError::from)
            .unwrap_err()
            .code(),
        "command.cancelled"
    );
    drop(job);
    assert!(!engine.dispatch(brick_engine::CancelJob { job: 1 }).unwrap());
}

#[test]
fn a_damaged_stored_file_crosses_the_bridge_as_a_stable_code() {
    let dir = tempfile::tempdir().unwrap();
    let files = brick_engine::files::FileStore::open(dir.path()).unwrap();
    let seal = files.write_bytes("page", b"contents").unwrap();
    let other = files.write_bytes("other", b"contents").unwrap();
    let error = files
        .read_to_vec("page", &other.key)
        .map_err(EngineError::from)
        .unwrap_err();
    assert_eq!(error.code(), "files.corrupt");
    assert!(files.read_to_vec("page", &seal.key).is_ok());
}
