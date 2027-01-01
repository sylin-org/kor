use std::any::{Any, TypeId, type_name};

use super::{Arguments, Value};

// The same argument implementation describes a dependency and borrows the
// checked value. There is no separate list for the contributor to maintain.
#[derive(Clone, Copy)]
pub struct Input {
    pub(super) id: TypeId,
    pub(super) name: &'static str,
    pub(super) need: Need,
}

impl Input {
    pub(super) fn of<T: Any>(need: Need) -> Self {
        Self {
            id: TypeId::of::<T>(),
            name: type_name::<T>(),
            need,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Need {
    One,
    Context,
    Optional,
    All,
    Declarations,
}

impl Need {
    pub(super) fn optional(self) -> bool {
        matches!(self, Self::Optional | Self::Declarations)
    }

    pub(super) fn all(self) -> bool {
        matches!(self, Self::All | Self::Declarations)
    }
}

trait Argument {
    type Target: Any + Send + Sync;
    type Borrow<'a>;
    const NEED: Need;
    fn borrow<'a>(value: impl Iterator<Item = &'a Value>) -> Self::Borrow<'a>;

    fn input() -> Input {
        Input::of::<Self::Target>(Self::NEED)
    }
}

impl<T: Any + Send + Sync> Argument for &'static T {
    type Target = T;
    type Borrow<'a> = &'a T;
    const NEED: Need = Need::One;

    fn borrow<'a>(mut value: impl Iterator<Item = &'a Value>) -> &'a T {
        value
            .next()
            .and_then(|v| v.downcast_ref())
            .expect("required input checked at binding")
    }
}

impl<T: Any + Send + Sync> Argument for Option<&'static T> {
    type Target = T;
    type Borrow<'a> = Option<&'a T>;
    const NEED: Need = Need::Optional;

    fn borrow<'a>(mut value: impl Iterator<Item = &'a Value>) -> Option<&'a T> {
        value
            .next()
            .map(|v| v.downcast_ref().expect("optional input checked at binding"))
    }
}

impl<T: Any + Send + Sync> Argument for Vec<&'static T> {
    type Target = T;
    type Borrow<'a> = Vec<&'a T>;
    const NEED: Need = Need::All;

    fn borrow<'a>(value: impl Iterator<Item = &'a Value>) -> Vec<&'a T> {
        value
            .map(|v| v.downcast_ref().expect("all inputs checked at binding"))
            .collect()
    }
}

/// A signature KoR can bind. Functions and closures taking zero to twelve
/// `&T`, `Option<&T>` or `Vec<&T>` arguments implement this automatically.
/// Use this bound to wrap [`provide`](crate::provide) or [`App::bind`](crate::App::bind)
/// in another crate. Rust infers `Args` from the function parameters.
#[diagnostic::on_unimplemented(
    message = "this function does not describe a KoR composition",
    note = "use a synchronous function with zero to twelve borrowed inputs (&T, Option<&T> or Vec<&T>) and an owned result"
)]
pub trait Function<Args> {
    /// The result of one call.
    type Output;
    #[doc(hidden)]
    fn inputs() -> Vec<Input>;
    #[doc(hidden)]
    fn invoke(&self, args: Arguments<'_>) -> Self::Output;
}

// The first Fn bound infers the argument types. The second requires the
// function to accept the short borrows of this particular invocation.
macro_rules! signature {
    ($($i:tt: $arg:ident),*) => {
        impl<Func, R, $($arg: Argument),*> Function<($($arg,)*)> for Func
        where
            Func: Fn($($arg),*) -> R + for<'a> Fn($($arg::Borrow<'a>),*) -> R,
        {
            type Output = R;

            fn inputs() -> Vec<Input> {
                vec![$($arg::input()),*]
            }

            fn invoke(&self, _args: Arguments<'_>) -> R {
                self($($arg::borrow(_args.get($i))),*)
            }
        }
    };
}

signature!();
signature!(0: A);
signature!(0: A, 1: B);
signature!(0: A, 1: B, 2: C);
signature!(0: A, 1: B, 2: C, 3: D);
signature!(0: A, 1: B, 2: C, 3: D, 4: E);
signature!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F);
signature!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G);
signature!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G, 7: H);
signature!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G, 7: H, 8: I);
signature!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G, 7: H, 8: I, 9: J);
signature!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G, 7: H, 8: I, 9: J, 10: K);
signature!(0: A, 1: B, 2: C, 3: D, 4: E, 5: F, 6: G, 7: H, 8: I, 9: J, 10: K, 11: L);
