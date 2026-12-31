#![forbid(unsafe_code)]

pub mod erp;
pub mod journal;

use accounting::{AuditSink, Books, Ledger, TLS, TlsVerify, accounting};
use kor::{CompositionError, Deployment, Module, Provider, provide};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary(pub &'static str, pub Books);

fn summary(code: &'static str) -> Provider {
    provide(move |books: &Books| Summary(code, books.clone()))
}

pub fn brazil(deployment: &Deployment) -> Result<Module, CompositionError> {
    Ok(Module::new()
        .deployment(deployment.section("brazil"))
        .local_named("accounting", accounting()?)?
        .local(AuditSink("sped-br"))
        .with(summary("BR")))
}

pub fn portugal(deployment: &Deployment) -> Result<Module, CompositionError> {
    Ok(Module::new()
        .deployment(deployment.section("portugal"))
        .local_named("accounting", accounting()?)?
        .select::<Ledger>("accounting/payables")
        .pin(TLS, TlsVerify(false))
        .with(summary("PT")))
}
