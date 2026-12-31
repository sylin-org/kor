//! Observe which reads ask the real driver for payloads.

use kor_data_relational::{Column, Database, Error, Session, Value};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Clone, Default)]
pub struct Payloads(Arc<AtomicUsize>);

impl Payloads {
    pub fn expect(&self, expected: usize) {
        assert_eq!(self.0.load(Ordering::Relaxed), expected, "payload SELECTs");
    }
}

pub fn payloads(db: &Database) -> (Database, Payloads) {
    let reads = Payloads::default();
    let counter = reads.clone();
    let observed = db.clone().wrap_sessions(move |driver| Observed {
        driver,
        reads: counter.clone(),
    });
    (observed, reads)
}

struct Observed {
    driver: Box<dyn Session>,
    reads: Payloads,
}

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        let statement = sql.trim_start().to_ascii_lowercase();
        if let Some((columns, source)) = statement.split_once(" from ")
            && columns.starts_with("select ")
            && (columns.contains("payload")
                || (columns.contains('*') && source.contains("__kor_content_")))
        {
            self.reads.0.fetch_add(1, Ordering::Relaxed);
        }
        self.driver.query(sql, params)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        self.driver.execute(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.driver.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.driver.unique_keys(table)
    }
}
