use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

use toml_edit::{Document, TableLike, Value};

use super::{Deployment, Input, SettingError};

impl Deployment {
    /// Read an explicitly chosen UTF-8 document once, at assembly time.
    pub fn from_toml_file(path: impl AsRef<Path>) -> Result<Self, SettingError> {
        let contents = std::fs::read_to_string(path).map_err(|e| SettingError::Read(e.kind()))?;
        Self::from_toml(&contents)
    }

    /// Parse a TOML document into dotted keys. The setting owner interprets
    /// each scalar only when it is selected. Two spellings cannot share a key.
    ///
    /// ```
    /// use kor::{Deployment, Setting, SettingSource};
    /// let input = Deployment::from_toml("[listener]\nenabled = false")?;
    /// let enabled = Setting::new("listener.enabled", true).resolve(&input)?;
    /// assert!(!enabled.value);
    /// assert_eq!(enabled.source, SettingSource::Deployment { line: Some(2) });
    /// # Ok::<(), kor::SettingError>(())
    /// ```
    pub fn from_toml(contents: &str) -> Result<Self, SettingError> {
        let mut starts = vec![0];
        starts.extend(contents.match_indices('\n').map(|(i, _)| i + 1));
        let line = |span: Range<usize>| starts.partition_point(|i| *i <= span.start);
        let doc = Document::parse(contents).map_err(|e| SettingError::Document {
            line: e.span().map(line),
        })?;
        let mut inputs = BTreeMap::new();
        Self::collect_table(&mut inputs, doc.as_table(), None, contents, &line)?;
        Ok(Self {
            inputs: inputs.into(),
            prefix: String::new(),
        })
    }

    fn collect_table(
        inputs: &mut BTreeMap<String, Input>,
        table: &dyn TableLike,
        prefix: Option<&str>,
        contents: &str,
        line: &impl Fn(Range<usize>) -> usize,
    ) -> Result<(), SettingError> {
        for (key, item) in table.iter() {
            let name = match prefix {
                Some(parent) => format!("{parent}.{key}"),
                None => key.to_owned(),
            };
            let text = match item.as_value() {
                Some(Value::String(s)) => Some(s.value().clone()),
                Some(Value::Integer(n)) => Some(n.value().to_string()),
                Some(Value::Boolean(b)) => Some(b.value().to_string()),
                // Preserve the decimal point or exponent for integer parsers.
                Some(Value::Float(n)) => n.span().map(|span| contents[span].to_owned()),
                Some(Value::Datetime(t)) => Some(t.value().to_string()),
                _ => None,
            };
            let at = item.span().or_else(|| table.key(key)?.span()).map(line);
            if let Some(children) = item.as_table_like() {
                Self::collect_table(inputs, children, Some(&name), contents, line)?;
            }
            let input = Input {
                text,
                line: at,
                table: item.is_table_like(),
            };
            if let Some(previous) = inputs.insert(name, input) {
                return Err(SettingError::Document {
                    line: previous.line.max(at),
                });
            }
        }
        Ok(())
    }
}
