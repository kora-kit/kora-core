use brick_command::{Command, CommandBus, CommandError, JobId, JobRegistry};

use crate::SharedStore;

pub struct GetSetting {
    pub key: String,
}

impl Command for GetSetting {
    const NAME: &'static str = "core.settings.get";
    type Output = Option<Vec<u8>>;
}

pub struct PutSetting {
    pub key: String,
    pub value: Vec<u8>,
}

impl Command for PutSetting {
    const NAME: &'static str = "core.settings.put";
    type Output = ();
}

pub struct GetEngineInfo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineInfo {
    pub version: String,
    pub schema_version: u32,
}

impl Command for GetEngineInfo {
    const NAME: &'static str = "core.engine.info";
    type Output = EngineInfo;
}

pub struct CancelJob {
    pub job: u64,
}

impl Command for CancelJob {
    const NAME: &'static str = "core.job.cancel";
    type Output = bool;
}

const MAX_SETTING_KEY: usize = 256;
const MAX_SETTING_VALUE: usize = 1 << 20;

fn check_key<C: Command>(key: &str) -> Result<(), CommandError> {
    if key.is_empty() || key.len() > MAX_SETTING_KEY {
        return Err(CommandError::invalid::<C>("setting keys are 1 to 256 bytes"));
    }
    Ok(())
}

pub(crate) fn register_core(bus: &mut CommandBus, store: &SharedStore, jobs: &JobRegistry) -> Result<(), CommandError> {
    let s = store.clone();
    bus.register(move |command: GetSetting| {
        check_key::<GetSetting>(&command.key)?;
        s.command::<GetSetting, _>(|store| store.setting(&command.key))
    })?;
    let s = store.clone();
    bus.register(move |command: PutSetting| {
        check_key::<PutSetting>(&command.key)?;
        if command.value.len() > MAX_SETTING_VALUE {
            return Err(CommandError::invalid::<PutSetting>("setting values are at most 1 MiB"));
        }
        s.command::<PutSetting, _>(|store| store.put_setting(&command.key, &command.value))
    })?;
    let s = store.clone();
    bus.register(move |_: GetEngineInfo| {
        let schema_version = s.command::<GetEngineInfo, _>(|store| store.applied_version("core"))?;
        Ok(EngineInfo {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            schema_version,
        })
    })?;
    let jobs = jobs.clone();
    bus.register(move |command: CancelJob| Ok(jobs.cancel(JobId::from_value(command.job))))?;
    Ok(())
}
