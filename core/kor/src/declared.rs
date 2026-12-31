//! Declaration evidence for the entity and value attributes. A concrete
//! value knows its own fields, even if LinqR does not query all of them.
//! Other types contribute one leaf. This keeps scalar aliases transparent
//! and leaves an unverified nested struct visibly incomplete.
use std::marker::PhantomData;

pub trait Embedded {
    fn paths() -> Vec<Vec<&'static str>>;
}

impl<T: Embedded> Embedded for Option<T> {
    fn paths() -> Vec<Vec<&'static str>> {
        T::paths()
    }
}

pub struct Field<T>(PhantomData<fn() -> T>);

pub fn field<T>() -> Field<T> {
    Field(PhantomData)
}

pub trait Declare {
    fn declare(self, name: &'static str, into: &mut Vec<Vec<&'static str>>);
}

// Method resolution runs at the concrete field declaration. A known
// value uses both borrows. A scalar needs just one.
impl<T: Embedded> Declare for &&Field<T> {
    fn declare(self, name: &'static str, into: &mut Vec<Vec<&'static str>>) {
        for mut path in T::paths() {
            path.insert(0, name);
            into.push(path);
        }
    }
}

impl<T> Declare for &Field<T> {
    fn declare(self, name: &'static str, into: &mut Vec<Vec<&'static str>>) {
        into.push(vec![name]);
    }
}
