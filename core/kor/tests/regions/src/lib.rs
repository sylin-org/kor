#![forbid(unsafe_code)]

use accounting::Clock;
use kor::{App, CompositionError, Deployment, Module, Plan, RunError, Setting};
use regions::{Summary, brazil, portugal};

pub struct RetryEnabled(pub bool);
const RETRY: Setting<RetryEnabled> = Setting::parse("retry.enabled", RetryEnabled(false), |s| {
    s.parse().ok().map(RetryEnabled)
});

pub fn suite(clock: Clock, input: &Deployment) -> Result<Plan, CompositionError> {
    let erp = Module::new()
        .with_named("brazil", brazil(input)?)?
        .with_named("portugal", portugal(input)?)?;
    App::new()
        .with_named("clock", clock)?
        .with(RETRY.offer())
        .with_named("erp", erp)?
        .require_all::<Summary>()
        .build()
}

pub fn summaries(plan: &Plan) -> Result<Vec<Summary>, RunError> {
    plan.run(|all: Vec<&Summary>| all.into_iter().cloned().collect())
}
