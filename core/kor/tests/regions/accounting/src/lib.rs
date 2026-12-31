#![forbid(unsafe_code)]

pub mod inbox;

use kor::{CompositionError, Module, Setting, provide};

pub struct Ledger(pub &'static str);
pub struct AuditSink(pub &'static str);
pub struct Clock(pub u64);
pub struct TlsVerify(pub bool);

/// An independent contract for contributors that keep a journal.
pub trait Entries: Send + Sync {
    fn entries(&self) -> usize;
}

pub const TLS: Setting<TlsVerify> = Setting::parse("tls.verify", TlsVerify(true), |s| {
    s.parse().ok().map(TlsVerify)
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Books {
    pub ledger: &'static str,
    pub verified: bool,
    pub audit: Option<&'static str>,
    pub closed_at: u64,
}

fn close_books(
    ledger: &Ledger,
    tls: &TlsVerify,
    audit: Option<&AuditSink>,
    clock: &Clock,
) -> Books {
    Books {
        ledger: ledger.0,
        verified: tls.0,
        audit: audit.map(|sink| sink.0),
        closed_at: clock.0,
    }
}

pub fn accounting() -> Result<Module, CompositionError> {
    Ok(Module::new()
        .with_named("receivables", Ledger("AR"))?
        .with_named("payables", Ledger("AP"))?
        .select::<Ledger>("receivables")
        .with(TLS.offer())
        .with(provide(close_books)))
}
