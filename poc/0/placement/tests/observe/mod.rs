//! Count payload selections and file opens on the real stores.

use kor_data_relational::{Column, Database, Error, Session, Value};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Default)]
pub struct Reads {
    selects: Arc<AtomicUsize>,
    #[cfg(feature = "storage")]
    opens: Option<Arc<AtomicUsize>>,
}

struct Observed<T> {
    inner: T,
    reads: Arc<AtomicUsize>,
}

impl Reads {
    pub fn expect(&self, expected: usize) {
        assert_eq!(
            self.selects.load(Ordering::SeqCst),
            expected,
            "payload SELECTs"
        );
        #[cfg(feature = "storage")]
        if let Some(opens) = &self.opens {
            assert_eq!(opens.load(Ordering::SeqCst), expected, "file opens");
        }
    }

    pub fn database(&self, db: &Database) -> Database {
        let reads = self.selects.clone();
        db.clone().wrap_sessions(move |inner| Observed {
            inner,
            reads: reads.clone(),
        })
    }
}

impl Session for Observed<Box<dyn Session>> {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        // Checking the library identity alone must not count as fetching the payload.
        let statement = sql.trim_start().to_ascii_lowercase();
        if let Some((columns, source)) = statement.split_once(" from ")
            && columns.starts_with("select ")
            && (columns.contains("payload")
                || (columns.contains('*') && source.contains("__kor_content_")))
        {
            self.reads.fetch_add(1, Ordering::SeqCst);
        }
        self.inner.query(sql, params)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        self.inner.execute(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.inner.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.inner.unique_keys(table)
    }
}

#[cfg(feature = "storage")]
mod files {
    use super::*;
    use kor_storage::{Library, Metadata, Objects, Version};
    use kor_storage_file::Files;
    use std::io::{self, Read};
    use std::path::Path;

    impl Reads {
        pub async fn files(&mut self, directory: &Path) -> io::Result<Library> {
            let inner = Files::open(directory).await?;
            let reads = Arc::new(AtomicUsize::new(0));
            self.opens = Some(reads.clone());
            Ok(Library::new(Observed { inner, reads }))
        }
    }

    impl Objects for Observed<Files> {
        fn identity(&self) -> u128 {
            self.inner.identity()
        }

        fn open(&self, version: Version) -> io::Result<Box<dyn Read + Send>> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            self.inner.open(version)
        }

        fn publish(&self, version: Version, source: &mut dyn Read) -> io::Result<Metadata> {
            self.inner.publish(version, source)
        }
    }
}
