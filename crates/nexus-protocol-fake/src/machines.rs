//! The `machines` operations: the person's cloud machines as the setup has them, and what the person does with one.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::machines::{ChangeMachineArgs, MachineChange, MachineHold, MachineState};
use nexus_protocol::wire::Time;
use serde_json::{Value, json};

use crate::calls::{Answer, Effect, parse};
use crate::{FakeServer, Follows, Watch, clock};

const MINUTE_MS: u64 = 60_000;

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

impl FakeServer {
    /// The first push of a watch on the machines: all of them.
    pub(crate) fn start_machines(&mut self, sub: u32) {
        let watch = Watch {
            session: String::new(),
            follows: Follows::Machines,
            read: 0,
        };
        self.watches.insert(sub, watch);
        let payload = json!({"reset": true, "more": false, "rows": self.machines, "removed": []});
        self.send_to(sub, "machinesChanged", payload, None);
    }

    pub(crate) fn tell_machine(&mut self, id: &str) {
        let Some(machine) = self.machines.iter().find(|machine| machine.id == id) else {
            return;
        };
        let payload = json!({"reset": false, "more": false, "rows": [machine], "removed": []});
        let follows = |watch: &Watch| matches!(watch.follows, Follows::Machines);
        let subs: Vec<u32> = self
            .watches
            .iter()
            .filter(|(_, watch)| follows(watch))
            .map(|(sub, _)| *sub)
            .collect();
        for sub in subs {
            self.send_to(sub, "machinesChanged", payload.clone(), None);
        }
    }

    pub(crate) fn change_machine(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: ChangeMachineArgs = parse(args)?;
        let (now, clock) = (Time(self.now()), self.clock);
        let machine = self.machines.iter_mut().find(|machine| machine.id == args.machine);
        let machine = machine.ok_or_else(|| refused("machine", "There is no such machine."))?;
        let before = machine.clone();
        match args.change {
            MachineChange::Wake => {
                machine.state = MachineState::Ready;
                machine.online = true;
                machine.sleeping_since = None;
                machine.sleep_reason = None;
            }
            MachineChange::Sleep => {
                machine.state = MachineState::Sleeping;
                machine.online = false;
                machine.sleeping_since = machine.sleeping_since.take().or(Some(now));
                machine.sleep_at = None;
                machine.hold = None;
            }
            MachineChange::Hold { .. } if machine.state != MachineState::Ready => {
                return Err(refused(
                    "machine",
                    "Only a machine that runs can stay awake. Wake it first.",
                ));
            }
            MachineChange::Hold { minutes: Some(0) } => {
                return Err(refused("change", "A machine stays awake for a minute or more."));
            }
            MachineChange::Hold { minutes } => {
                let until = minutes.map(|minutes| Time(clock::time(clock + u64::from(minutes) * MINUTE_MS)));
                // The later end wins, and one with no end is the latest.
                let longer = |hold: &MachineHold| match (&hold.until, &until) {
                    (None, _) => true,
                    (Some(_), None) => false,
                    (Some(held), Some(until)) => held.0 >= until.0,
                };
                if !machine.hold.as_ref().is_some_and(longer) {
                    machine.hold = Some(MachineHold { until });
                }
            }
            MachineChange::Release => machine.hold = None,
        }
        if *machine != before {
            after.push(Effect::MachineChanged(args.machine));
        }
        Ok(json!({"machine": machine}))
    }
}
