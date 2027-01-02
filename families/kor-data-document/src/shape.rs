//! Resolve the declared object shape once, before an adapter opens a collection.

use crate::Error;
use kor_data::{
    Entity,
    provider::{managed, unique_fields},
};
use linqr::{
    entity::{ColumnDef, Schema},
    ir::{Scalar, ValueKind},
};

#[derive(Clone)]
pub struct Layout {
    pub name: String,
    pub schema: &'static Schema,
    pub fields: Vec<Field>,
    pub keys: Vec<usize>,
    /// Required physical coordinates on the document, in key order.
    pub scope: Vec<String>,
    /// Ordered index paths, starting with the scoped primary key.
    pub unique: Vec<Vec<String>>,
    pub fingerprint: String,
}

#[derive(Clone)]
pub struct Field {
    pub name: &'static str,
    pub optional: bool,
    pub shape: Shape,
}

#[derive(Clone)]
pub enum Shape {
    Leaf(usize, ValueKind),
    Object(Vec<Field>),
}

fn path(c: &ColumnDef) -> String {
    c.path.join(".")
}

impl Layout {
    fn check_name(name: &str) -> Result<(), Error> {
        if name.is_empty()
            || name.starts_with("__kor_")
            || name.starts_with("system.")
            || name.contains(['\0', '$'])
        {
            return Err(Error::Schema);
        }
        Ok(())
    }

    pub(crate) fn new<T: Entity>(name: String) -> Result<Self, Error> {
        Self::check_name(&name)?;
        let schema = T::schema();
        if schema.key != T::KEY_FIELDS || schema.key.is_empty() {
            return Err(Error::Schema);
        }
        if !managed::owned_content::<T>()
            .map_err(|_| Error::Incomplete)?
            .is_empty()
        {
            return Err(Error::Incomplete);
        }
        let mut fields = vec![];
        for (i, column) in schema.columns.iter().enumerate() {
            insert(&mut fields, column, i, 0)?;
        }
        let keys: Vec<_> = T::KEY_FIELDS.iter().map(|id| usize::from(id.0)).collect();
        let fingerprint = linqr_store::schema_fingerprint(schema, "kor/document/2", path)
            .map_err(|_| Error::Schema)?;
        let mut layout = Self {
            name,
            schema,
            fields,
            keys,
            scope: Vec::new(),
            unique: Vec::new(),
            fingerprint,
        };
        layout.indexes::<T>()?;
        Ok(layout)
    }

    pub(crate) fn scoped<T: linqr::HasKey>(
        &self,
        name: String,
        keys: &[(&'static str, String)],
    ) -> Result<Self, Error> {
        Self::check_name(&name)?;
        let mut layout = self.clone();
        layout.name = name;
        for (key, _) in keys {
            if key.is_empty() || key.contains(['.', '$', '\0']) {
                return Err(Error::Schema);
            }
            // Binary values preserve the exact scope identity, including NUL.
            layout.scope.push(format!("__kor_scope_{key}"));
        }
        layout.indexes::<T>()?;
        Ok(layout)
    }

    fn indexes<T: linqr::HasKey>(&mut self) -> Result<(), Error> {
        let mut primary = self.scope.clone();
        for &i in &self.keys {
            let key = self.schema.columns.get(i).ok_or(Error::Schema)?;
            if key.nullable {
                return Err(Error::Unsupported);
            }
            primary.push(path(key));
        }
        let mut unique = vec![primary];
        for column in unique_fields::<T>() {
            if column.nullable {
                return Err(Error::Unsupported);
            }
            // Narrower coordinates cannot divide a wider unique claim.
            let axis = column.note("kor.data", "unique").ok_or(Error::Schema)?;
            let scoped = format!("__kor_scope_{axis}");
            let mut index: Vec<_> = self
                .scope
                .iter()
                .filter(|name| **name == scoped)
                .cloned()
                .collect();
            index.push(path(column));
            if !unique.contains(&index) {
                unique.push(index);
            }
        }
        self.unique = unique;
        Ok(())
    }

    pub fn key_path(&self, i: usize) -> String {
        path(&self.schema.columns[i])
    }

    pub(crate) fn validate(&self, values: &[Scalar]) -> Result<(), Error> {
        if values.len() != self.schema.columns.len()
            || self
                .schema
                .columns
                .iter()
                .zip(values)
                .any(|(c, v)| !(c.domain.contains(v) || (c.nullable && matches!(v, Scalar::Null))))
        {
            return Err(Error::InvalidValue);
        }
        Ok(())
    }
}

fn insert(fields: &mut Vec<Field>, c: &ColumnDef, index: usize, depth: usize) -> Result<(), Error> {
    let name = *c.path.get(depth).ok_or(Error::Schema)?;
    if (depth == 0 && (name == "_id" || name.starts_with("__kor_scope_")))
        || name.is_empty()
        || name.contains(['.', '\0'])
        || name.starts_with('$')
    {
        return Err(Error::Schema);
    }
    let position = fields.iter().position(|f| f.name == name);
    if depth + 1 == c.path.len() {
        if position.is_some() {
            return Err(Error::Schema);
        }
        fields.push(Field {
            name,
            optional: c.nullable && c.required_in().is_none(),
            shape: Shape::Leaf(index, c.value_type().kind),
        });
        return Ok(());
    }
    let i = position.unwrap_or_else(|| {
        fields.push(Field {
            name,
            optional: false,
            shape: Shape::Object(vec![]),
        });
        fields.len() - 1
    });
    let field = &mut fields[i];
    field.optional |= c.required_in() == Some(depth + 1);
    let Shape::Object(children) = &mut field.shape else {
        return Err(Error::Schema);
    };
    insert(children, c, index, depth + 1)
}

impl Field {
    /// A present optional struct always has a non-null witness in LinqR.
    pub fn absent(&self, values: &[Scalar]) -> bool {
        match &self.shape {
            Shape::Leaf(i, _) => matches!(values[*i], Scalar::Null),
            Shape::Object(fields) => {
                self.optional && fields.iter().all(|child| child.absent(values))
            }
        }
    }
}
