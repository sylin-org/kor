use kor_data_relational::{Column, Error as SqlError, Session, Value};

pub struct Observed(pub Box<dyn Session>);

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        self.0.query(sql, params)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        self.0.execute(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, SqlError> {
        self.0.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.0.unique_keys(table)
    }
}
