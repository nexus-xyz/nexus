use futures::future::BoxFuture;
use nexus_workbench::linked::cloud::{CloudRefusal, CloudSession, CloudSessions, CloudStart, GatewaySessions};
use nexus_workbench::linked::local_child::{
    Delivered, GatewayLocalChildren, LocalChildren as LocalRoutes, Queued, Turn,
};
use serde_json::Value;

use crate::secrets::{HistorySecrets, UNAVAILABLE};

fn unavailable() -> CloudRefusal {
    CloudRefusal {
        status: 0,
        code: None,
        message: UNAVAILABLE.into(),
    }
}

pub(crate) struct CloudChildren(pub GatewaySessions, pub HistorySecrets);

impl CloudSessions for CloudChildren {
    fn start(&self, mut start: CloudStart) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        let redactor = self.1.snapshot();
        let result = redactor
            .content(&mut start.prompt)
            .and_then(|()| redactor.content(&mut start.title));
        match result {
            Ok(()) => self.0.start(start),
            Err(_) => Box::pin(async { Err(unavailable()) }),
        }
    }

    fn read(&self, id: String) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        self.0.read(id)
    }

    fn message(&self, id: String, mut text: String) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        match self.1.snapshot().content(&mut text) {
            Ok(()) => self.0.message(id, text),
            Err(_) => Box::pin(async { Err(unavailable()) }),
        }
    }

    fn stop(&self, id: String) -> BoxFuture<'static, Result<CloudSession, CloudRefusal>> {
        self.0.stop(id)
    }

    fn history(&self, machine: String, thread: String) -> BoxFuture<'static, Result<Value, CloudRefusal>> {
        self.0.history(machine, thread)
    }
}

pub(crate) struct LocalChildren(pub GatewayLocalChildren, pub HistorySecrets);

impl LocalRoutes for LocalChildren {
    fn queue(&self, computer: String) -> BoxFuture<'static, Result<Vec<Queued>, CloudRefusal>> {
        self.0.queue(computer)
    }

    fn take(&self, session: String, computer: String) -> BoxFuture<'static, Result<i64, CloudRefusal>> {
        self.0.take(session, computer)
    }

    fn delivered(&self, session: String, mut delivered: Delivered) -> BoxFuture<'static, Result<(), CloudRefusal>> {
        let redactor = self.1.snapshot();
        let result = match &mut delivered.error {
            Some(error) => redactor.content(error),
            None => redactor.require_available(),
        };
        match result {
            Ok(()) => self.0.delivered(session, delivered),
            Err(_) => Box::pin(async { Err(unavailable()) }),
        }
    }

    fn turn(&self, session: String, mut turn: Turn) -> BoxFuture<'static, Result<(), CloudRefusal>> {
        match self.1.snapshot().content(&mut turn.text) {
            Ok(()) => self.0.turn(session, turn),
            Err(_) => Box::pin(async { Err(unavailable()) }),
        }
    }
}
