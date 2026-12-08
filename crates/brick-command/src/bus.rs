use std::any::{Any, TypeId};
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::CommandError;

pub trait Command: Send + 'static {
    const NAME: &'static str;
    type Output: Send + 'static;
}

pub trait Handler<C: Command>: Send + Sync + 'static {
    fn handle(&self, command: C) -> Result<C::Output, CommandError>;
}

impl<C, F> Handler<C> for F
where
    C: Command,
    F: Fn(C) -> Result<C::Output, CommandError> + Send + Sync + 'static,
{
    fn handle(&self, command: C) -> Result<C::Output, CommandError> {
        self(command)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRecord {
    pub name: &'static str,
    pub succeeded: bool,
}

pub trait Observer: Send + Sync + 'static {
    fn observe(&self, record: &CommandRecord);
}

struct Entry {
    name: &'static str,
    handler: Box<dyn Any + Send + Sync>,
}

#[derive(Default)]
pub struct CommandBus {
    handlers: BTreeMap<TypeId, Entry>,
    observers: Vec<Arc<dyn Observer>>,
}

impl CommandBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<C, H>(&mut self, handler: H) -> Result<(), CommandError>
    where
        C: Command,
        H: Handler<C>,
    {
        let key = TypeId::of::<C>();
        if self.handlers.contains_key(&key) || self.names().any(|name| name == C::NAME) {
            return Err(CommandError::AlreadyRegistered(C::NAME));
        }
        let handler: Arc<dyn Handler<C>> = Arc::new(handler);
        self.handlers.insert(
            key,
            Entry {
                name: C::NAME,
                handler: Box::new(handler),
            },
        );
        Ok(())
    }

    pub fn observe(&mut self, observer: Arc<dyn Observer>) {
        self.observers.push(observer);
    }

    pub fn dispatch<C: Command>(&self, command: C) -> Result<C::Output, CommandError> {
        let result = match self
            .handlers
            .get(&TypeId::of::<C>())
            .and_then(|entry| entry.handler.downcast_ref::<Arc<dyn Handler<C>>>())
        {
            Some(handler) => handler.handle(command),
            None => Err(CommandError::NoHandler(C::NAME)),
        };
        let record = CommandRecord {
            name: C::NAME,
            succeeded: result.is_ok(),
        };
        for observer in &self.observers {
            observer.observe(&record);
        }
        result
    }

    pub fn is_registered<C: Command>(&self) -> bool {
        self.handlers.contains_key(&TypeId::of::<C>())
    }

    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.handlers.values().map(|entry| entry.name)
    }
}
