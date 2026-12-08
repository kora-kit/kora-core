use std::path::Path;
use std::sync::{Arc, Mutex};

use brick_command::{Command, CommandBus, CommandError, JobGuard, JobRegistry, Observer, ProgressSink};
use brick_storage::{CORE_SCHEMA, SchemaSet, StorageKey, Store};

use crate::EngineError;
use crate::core_commands::register_core;

#[derive(Clone)]
pub struct SharedStore(Arc<Mutex<Store>>);

impl SharedStore {
    pub fn with<T>(&self, work: impl FnOnce(&mut Store) -> Result<T, EngineError>) -> Result<T, EngineError> {
        let mut store = self.0.lock().map_err(|_| EngineError::StoreUnavailable)?;
        work(&mut store)
    }

    pub fn command<C: Command, T>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, brick_storage::StorageError>,
    ) -> Result<T, CommandError> {
        let mut store = self
            .0
            .lock()
            .map_err(|_| CommandError::failed::<C>("the store is unavailable"))?;
        work(&mut store).map_err(|error| CommandError::failed::<C>(error.to_string()))
    }
}

type Registrar = Box<dyn FnOnce(&mut CommandBus, &SharedStore) -> Result<(), CommandError>>;

#[derive(Default)]
pub struct EngineBuilder {
    schemas: Vec<SchemaSet>,
    registrars: Vec<Registrar>,
    observers: Vec<Arc<dyn Observer>>,
}

impl EngineBuilder {
    pub fn schema(mut self, schema: SchemaSet) -> Self {
        self.schemas.push(schema);
        self
    }

    pub fn commands(
        mut self,
        registrar: impl FnOnce(&mut CommandBus, &SharedStore) -> Result<(), CommandError> + 'static,
    ) -> Self {
        self.registrars.push(Box::new(registrar));
        self
    }

    pub fn observer(mut self, observer: Arc<dyn Observer>) -> Self {
        self.observers.push(observer);
        self
    }

    pub fn open(self, path: &Path, key: &StorageKey) -> Result<Engine, EngineError> {
        let schemas = self.all_schemas();
        let store = Store::open(path, key, &schemas)?;
        self.finish(store)
    }

    pub fn open_in_memory(self, key: &StorageKey) -> Result<Engine, EngineError> {
        let schemas = self.all_schemas();
        let store = Store::open_in_memory(key, &schemas)?;
        self.finish(store)
    }

    fn all_schemas(&self) -> Vec<SchemaSet> {
        std::iter::once(CORE_SCHEMA)
            .chain(self.schemas.iter().copied())
            .collect()
    }

    fn finish(self, store: Store) -> Result<Engine, EngineError> {
        let store = SharedStore(Arc::new(Mutex::new(store)));
        let jobs = JobRegistry::new();
        let mut bus = CommandBus::new();
        register_core(&mut bus, &store, &jobs)?;
        for registrar in self.registrars {
            registrar(&mut bus, &store)?;
        }
        for observer in self.observers {
            bus.observe(observer);
        }
        Ok(Engine { bus, store, jobs })
    }
}

#[flutter_rust_bridge::frb(opaque)]
pub struct Engine {
    bus: CommandBus,
    store: SharedStore,
    jobs: JobRegistry,
}

impl Engine {
    pub fn builder() -> EngineBuilder {
        EngineBuilder::default()
    }

    pub fn dispatch<C: Command>(&self, command: C) -> Result<C::Output, EngineError> {
        Ok(self.bus.dispatch(command)?)
    }

    pub fn command_names(&self) -> Vec<&'static str> {
        self.bus.names().collect()
    }

    pub fn begin_job(&self, sink: Arc<dyn ProgressSink>) -> JobGuard {
        self.jobs.begin(sink)
    }

    pub fn jobs(&self) -> &JobRegistry {
        &self.jobs
    }

    pub fn store(&self) -> &SharedStore {
        &self.store
    }
}
