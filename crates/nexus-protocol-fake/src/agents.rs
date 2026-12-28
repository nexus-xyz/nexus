//! The `agents` and `agentAccounts` operations: the server's agents as the setup has them. A sign-in waits for the
//! person at once, and any code but `wrong` ends it well.

use nexus_protocol::agents::{
    AccountState, AgentAccount, AgentChange, AgentSignIn, AgentStatus, ChangeAgentArgs, CheckAgentsArgs,
    ContinueAgentSignInArgs, SignInAgentArgs, SignInMode, SignInState, SignInStep, WatchAgentsArgs,
};
use nexus_protocol::error::ErrorObject;
use serde_json::{Value, json};

use crate::calls::{Answer, Effect, parse};
use crate::{FakeServer, Follows, Watch};

const LINK: &str = "https://sign-in.example.com/";
const CODE: &str = "ABCD-1234";
/// The account that a sign-in with `new` adds.
const ADDED: &str = "a_new";

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

fn agent<'a>(agents: &'a mut [AgentStatus], id: &str) -> Result<&'a mut AgentStatus, ErrorObject> {
    let found = agents.iter_mut().find(|agent| agent.agent == id);
    found.ok_or_else(|| refused("agent", "There is no such agent."))
}

fn account<'a>(agent: &'a mut AgentStatus, id: &str) -> Result<&'a mut AgentAccount, ErrorObject> {
    let found = agent.accounts.iter_mut().find(|account| account.id == id);
    found.ok_or_else(|| refused("account", "The agent has no such account."))
}

fn waits(sign_in: &mut AgentSignIn, mode: SignInMode) {
    sign_in.code = (mode == SignInMode::DeviceCode).then(|| CODE.to_owned());
    sign_in.takes_code = mode == SignInMode::Browser;
    sign_in.link = Some(LINK.to_owned());
    sign_in.state = SignInState::Waiting;
    sign_in.mode = mode;
}

fn ends(sign_in: &mut AgentSignIn, state: SignInState) {
    sign_in.state = state;
    (sign_in.link, sign_in.code, sign_in.message) = (None, None, None);
    sign_in.takes_code = false;
}

fn is_final(state: &SignInState) -> bool {
    !matches!(
        state,
        SignInState::Starting | SignInState::Waiting | SignInState::Reading
    )
}

/// The fake has the agents of one computer, as an engine does.
fn own(machine: Option<&String>) -> Result<(), ErrorObject> {
    machine.map_or(Ok(()), |_| {
        Err(refused("machine", "This server has only its own computer."))
    })
}

impl FakeServer {
    pub(crate) fn watch_agents(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: WatchAgentsArgs = parse(args)?;
        own(args.machine.as_ref())?;
        let sub = self.new_sub()?;
        after.push(Effect::WatchAgents { sub });
        Ok(json!({"sub": sub}))
    }

    /// The first push of a watch on the agents.
    pub(crate) fn start_agents(&mut self, sub: u32) {
        let watch = Watch {
            session: String::new(),
            follows: Follows::Agents,
            read: 0,
        };
        self.watches.insert(sub, watch);
        self.send_to(sub, "agentsChanged", json!({"agents": self.agents}), None);
    }

    /// The agents changed: each watch on them gets them all.
    pub(crate) fn tell_agents(&mut self) {
        let follows = |watch: &Watch| matches!(watch.follows, Follows::Agents);
        let watches = self.watches.iter().filter(|(_, watch)| follows(watch));
        for sub in watches.map(|(sub, _)| *sub).collect::<Vec<u32>>() {
            self.send_to(sub, "agentsChanged", json!({"agents": self.agents}), None);
        }
    }

    pub(crate) fn check_agents(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: CheckAgentsArgs = parse(args)?;
        own(args.machine.as_ref())?;
        if let Some(id) = &args.agent {
            agent(&mut self.agents, id)?;
        }
        self.install_ends();
        after.push(Effect::Agents);
        Ok(json!({}))
    }

    pub(crate) fn sign_in_agent(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: SignInAgentArgs = parse(args)?;
        own(args.machine.as_ref())?;
        if args.new && args.account.is_some() {
            return Err(refused("account", "A new account has no id yet."));
        }
        let agent = agent(&mut self.agents, &args.agent)?;
        let id = args.account.unwrap_or_default();
        if !args.new {
            account(agent, &id)?;
        }
        if agent.sign_in.as_ref().is_some_and(|running| !is_final(&running.state)) {
            return Err(ErrorObject::new(
                "sign_in_running",
                "A sign-in of this agent runs already.",
            ));
        }
        self.sign_ins += 1;
        let mut sign_in = AgentSignIn {
            id: format!("si_{}", self.sign_ins),
            account: (!args.new).then_some(id),
            mode: SignInMode::Browser,
            state: SignInState::Starting,
            link: None,
            opened: false,
            code: None,
            code_ends_at: None,
            takes_code: false,
            message: None,
        };
        waits(&mut sign_in, args.mode.unwrap_or(SignInMode::Browser));
        let answer = json!({"signIn": sign_in.id});
        agent.sign_in = Some(sign_in);
        after.push(Effect::Agents);
        Ok(answer)
    }

    pub(crate) fn continue_sign_in(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: ContinueAgentSignInArgs = parse(args)?;
        own(args.machine.as_ref())?;
        let running = self.agents.iter_mut().find_map(|agent| {
            let runs = |sign_in: &&mut AgentSignIn| sign_in.id == args.sign_in && !is_final(&sign_in.state);
            let sign_in = agent.sign_in.as_mut().filter(runs)?;
            Some((sign_in, &mut agent.accounts))
        });
        let Some((sign_in, accounts)) = running else {
            let error = ErrorObject::new("sign_in_not_open", "The sign-in is over.");
            return Err(error.with_param("signIn"));
        };
        match args.step {
            SignInStep::Cancel => ends(sign_in, SignInState::Cancelled),
            SignInStep::DeviceCode => waits(sign_in, SignInMode::DeviceCode),
            SignInStep::Code { .. } if !sign_in.takes_code => {
                return Err(refused("step", "This sign-in takes no code."));
            }
            SignInStep::Code { code } if code.expose() == "wrong" => {
                sign_in.message = Some("The code is not right.".to_owned());
            }
            SignInStep::Code { .. } => {
                ends(sign_in, SignInState::Done);
                let id = sign_in.account.get_or_insert_with(|| ADDED.to_owned());
                match accounts.iter_mut().find(|account| account.id == *id) {
                    Some(account) => account.state = AccountState::SignedIn,
                    None => accounts.push(AgentAccount {
                        id: id.clone(),
                        state: AccountState::SignedIn,
                        email: None,
                        plan: None,
                        starts: false,
                        skipped: false,
                        limits: Vec::new(),
                        limits_at: None,
                        resets: None,
                        problem: None,
                        ends_at: None,
                    }),
                }
            }
        }
        after.push(Effect::Agents);
        Ok(json!({}))
    }

    pub(crate) fn change_agent(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: ChangeAgentArgs = parse(args)?;
        own(args.machine.as_ref())?;
        let agent = agent(&mut self.agents, &args.agent)?;
        match args.change {
            AgentChange::StartOn { account: id } => {
                account(agent, &id)?;
                for account in &mut agent.accounts {
                    account.starts = account.id == id;
                }
            }
            AgentChange::SwitchAccounts { on } => agent.switches_accounts = Some(on),
            AgentChange::SkipAccount { account: id, skip } => account(agent, &id)?.skipped = skip,
            AgentChange::SignOut { account: id } => {
                let gone = account(agent, &id)?;
                gone.state = AccountState::SignedOut;
                (gone.email, gone.plan, gone.limits) = (None, None, Vec::new());
                let started = gone.starts;
                agent
                    .accounts
                    .retain(|account| account.id.is_empty() || account.id != id);
                // New sessions never start on an account that is gone.
                if started && !id.is_empty() {
                    account(agent, "")?.starts = true;
                }
            }
            AgentChange::UseReset { account: id } => {
                let account = account(agent, &id)?;
                let resets = account.resets.as_mut().filter(|resets| resets.available > 0);
                let Some(resets) = resets else {
                    return Err(ErrorObject::new("no_reset_left", "The account has no reset left."));
                };
                resets.available -= 1;
                account.limits.iter_mut().for_each(|limit| limit.used_percent = 0);
            }
        }
        after.push(Effect::Agents);
        Ok(json!({}))
    }
}
