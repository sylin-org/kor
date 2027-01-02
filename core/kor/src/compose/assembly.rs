//! A target interprets the plain values visible at its own installation.
//! The checked input list is also the source of its explanation.
use std::any::Any;
use std::cell::RefCell;
use std::error::Error;
use std::panic::Location;
use std::sync::{Arc, OnceLock};

use super::{Catalog, Factory, Input, Need, Provider};
use crate::scope::Fact;
use crate::{AppBuilder, CompositionError, Scope};

/// A read-only view of the host catalog. Presence includes local installations
/// and gives no access to their values.
#[derive(Clone, Default)]
pub struct Declarations(Arc<std::collections::HashMap<std::any::TypeId, Vec<usize>>>);
impl Declarations {
    pub fn contains<T: 'static>(&self) -> bool {
        self.0.contains_key(&std::any::TypeId::of::<T>())
    }
}

/// A borrowed declaration and its position in this application. The same
/// library source can supply two different installations.
pub struct Contribution<'a, T> {
    pub value: &'a T,
    pub declarations: &'a Declarations,
    pub id: usize,
    pub path: &'a [usize],
    pub name: Option<&'a str>,
    pub origin: &'static Location<'static>,
    scoped: &'a RefCell<Vec<(usize, Input)>>,
}

impl<T> Contribution<'_, T> {
    /// Retain a declared reader and expose its input on this installation.
    /// The input can arrive later, when the caller enters a scope.
    pub fn bind_optional<V>(&self, reader: &crate::ScopeInput<V>) -> crate::ScopeInput<V> {
        self.scoped.borrow_mut().push((
            self.id,
            Input {
                id: reader.input,
                name: reader.name,
                need: Need::Optional,
            },
        ));
        reader.clone()
    }
}

type Cause = Box<dyn Error + Send + Sync>;
type Collect = dyn Fn(&AppBuilder, &Catalog, &[usize], &RefCell<Vec<(usize, Input)>>) -> Result<Fact, Cause>
    + Send
    + Sync;

pub(super) struct Assembly {
    collect: Box<Collect>,
    pub value: OnceLock<Fact>,
}

/// Combine zero or more visible declarations into one owned value at build.
/// The slice follows declaration order. The receiving contributor interprets
/// order, checks conflicts and chooses the meaning of an empty set.
///
/// Only literal offers of `T` participate. Providers, settings and managed
/// resources are separate. Keep this function free of side effects. It runs
/// before installation callbacks and can reject the entire composition.
/// Consumers request `&U` in the same way as any other input.
///
/// ```
/// use kor::{App, Contribution, assemble};
/// use std::convert::Infallible;
///
/// struct Extension(&'static str);
/// struct Formats(Vec<&'static str>);
///
/// fn formats(items: &[Contribution<'_, Extension>]) -> Result<Formats, Infallible> {
///     Ok(Formats(items.iter().map(|item| item.value.0).collect()))
/// }
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let app = App::builder().with(assemble(formats)).with(Extension("csv")).build()?;
/// assert!(app.run(|formats: &Formats| formats.0.contains(&"csv"))?);
/// # Ok(())
/// # }
/// ```
pub fn assemble<T, U, E>(
    collect: impl Fn(&[Contribution<'_, T>]) -> Result<U, E> + Send + Sync + 'static,
) -> Provider
where
    T: Any + Send + Sync,
    U: Any + Send + Sync,
    E: Into<Cause>,
{
    let make = move |app: &AppBuilder,
                     catalog: &Catalog,
                     ids: &[usize],
                     scoped: &RefCell<Vec<(usize, Input)>>| {
        let declarations = Declarations(catalog.by_type.clone());
        let parts = ids
            .iter()
            .map(|&id| {
                let item = catalog.item(app, id);
                Contribution {
                    id,
                    declarations: &declarations,
                    scoped,
                    value: item.value::<T>().expect("checked literal input"),
                    path: catalog.path(Some(id)),
                    name: item.name(),
                    origin: item.origin(),
                }
            })
            .collect::<Vec<_>>();
        collect(&parts)
            .map(|value| Arc::new(value) as Fact)
            .map_err(Into::into)
    };
    Provider {
        lifecycle: None,
        role_owner: None,
        output: Input::of::<U>(Need::One),
        inputs: vec![Input::of::<T>(Need::Declarations)],
        make: Factory::Assemble(Assembly {
            collect: Box::new(make),
            value: OnceLock::new(),
        }),
    }
}

impl Catalog {
    pub(super) fn check_context(
        &self,
        app: &AppBuilder,
        id: usize,
        request: Input,
    ) -> Result<(), CompositionError> {
        let input = request.name;
        let source = self.item(app, id).value::<Provider>();
        if !source.is_some_and(|p| matches!(p.make, Factory::Assemble(_))) {
            return Err(CompositionError::NotAssembly { input });
        }
        // A removal preview sees the root fact installed by this very request.
        let facts = app.root.facts();
        if !app.built && facts.iter().any(|f| f.as_ref().type_id() == request.id) {
            return Err(CompositionError::ConflictingContext { input });
        }
        Ok(())
    }

    // Only the consuming build reaches this step. A bind or a removal
    // preview can validate the declarations but never calls their author.
    pub(super) fn assemble(&mut self, app: &mut AppBuilder) -> Result<(), CompositionError> {
        let scoped = RefCell::new(Vec::new());
        for (id, slot) in self.slots.iter().enumerate() {
            if slot.boundary.is_none()
                && let Some(setting) = &slot.setting
                && self
                    .choice(None, slot.output.id)
                    .is_none_or(|choice| choice == super::Choice::Fixed(id))
            {
                app.root.add_fact(setting.clone());
            }
            let item = self.item(app, id);
            let Some(Provider {
                make: Factory::Assemble(target),
                ..
            }) = item.value::<Provider>()
            else {
                continue;
            };
            let inputs = &slot.inputs[0].providers;
            let value = Scope::within(None, || (target.collect)(app, self, inputs, &scoped))
                .map_err(|source| CompositionError::Assembly {
                    output: slot.output.name,
                    address: app.diagnostic_label(item.path()),
                    origin: item.origin(),
                    source,
                })?;
            let fact = slot.context.then(|| value.clone());
            assert!(
                target.value.set(value).is_ok(),
                "one assembly per installation"
            );
            if let Some(fact) = fact {
                app.root.add_fact(fact);
            }
        }
        for (id, input) in scoped.into_inner() {
            let inputs = &mut self.slots[id].scoped;
            if !inputs.iter().any(|i| i.id == input.id) {
                inputs.push(input);
            }
        }
        Ok(())
    }
}
