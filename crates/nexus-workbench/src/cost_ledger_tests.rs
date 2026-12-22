use super::*;
use proptest::prelude::*;

#[test]
fn the_agents_total_replaces_the_estimate_of_its_turn() {
    let mut cost = CostLedger::new(1.0);
    cost.call(0.30, true);
    assert_eq!(cost.total(), 1.30);
    assert_eq!(cost.settled(), 1.0);

    // The estimate priced the turn above the agent's own figure, so the total goes down.
    assert_eq!(cost.end_turn(Some(0.25)), 0.25);
    assert_eq!(cost.total(), 1.25);
}

#[test]
fn without_a_reported_total_the_estimate_is_the_turns_cost() {
    let mut cost = CostLedger::new(0.0);
    cost.call(0.10, true);
    cost.call(0.20, true);
    assert_eq!(cost.end_turn(None), 0.10 + 0.20);
    assert_eq!(cost.total(), cost.settled());
}

#[test]
fn a_lower_agent_total_never_takes_back_a_call_between_turns() {
    let mut cost = CostLedger::new(0.0);
    cost.call(0.50, false);
    assert_eq!(cost.settled(), 0.50);

    cost.call(0.10, true);
    assert_eq!(cost.end_turn(Some(0.40)), 0.0);
    assert_eq!(cost.settled(), 0.50);
}

/// One thing that happens to a session's cost.
#[derive(Debug, Clone)]
enum Step {
    Call { cost: f64, in_turn: bool },
    EndTurn(Option<f64>),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (0.0..5.0f64, any::<bool>()).prop_map(|(cost, in_turn)| Step::Call { cost, in_turn }),
        1 => proptest::option::of(0.0..50.0f64).prop_map(Step::EndTurn),
    ]
}

/// The reference model, written apart from `CostLedger`: the open turn's calls as a list, and the settled cost as
/// the largest figure the process has reached.
#[derive(Debug, Default)]
struct Model {
    settled: f64,
    open: Vec<f64>,
}

impl Model {
    fn apply(&mut self, step: &Step) {
        match *step {
            Step::Call { cost, in_turn: true } => self.open.push(cost),
            Step::Call { cost, in_turn: false } => self.settled += cost,
            Step::EndTurn(Some(total)) => {
                self.settled = self.settled.max(total);
                self.open.clear();
            }
            Step::EndTurn(None) => {
                self.settled += self.open.drain(..).sum::<f64>();
            }
        }
    }
}

/// Float sums in another order differ in the last bits.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

proptest! {
    /// After every step of any sequence of calls and turn ends:
    /// - the total is the base, the settled cost and the open turn's calls;
    /// - the settled cost never goes down, and grows by exactly what `end_turn` returns;
    /// - with a reported total, the settled cost is the larger of the old one and that total.
    #[test]
    fn the_ledger_matches_the_model_after_every_step(
        base in 0.0..100.0f64,
        steps in proptest::collection::vec(step(), 0..40),
    ) {
        let mut cost = CostLedger::new(base);
        let mut model = Model::default();
        for step in &steps {
            let before = cost.settled();
            let turn = match *step {
                Step::Call { cost: call, in_turn } => {
                    cost.call(call, in_turn);
                    None
                }
                Step::EndTurn(total) => Some(cost.end_turn(total)),
            };
            model.apply(step);

            prop_assert!(cost.settled() >= before, "settled cost went down: {before} -> {}", cost.settled());
            if let Some(turn) = turn {
                prop_assert!(turn >= 0.0);
                prop_assert!(close(cost.settled(), before + turn));
            }
            prop_assert!(close(cost.settled(), base + model.settled), "settled {} != model {}", cost.settled(), base + model.settled);
            let open: f64 = model.open.iter().sum();
            prop_assert!(close(cost.total(), base + model.settled + open), "total {} != model {}", cost.total(), base + model.settled + open);
        }
    }
}
