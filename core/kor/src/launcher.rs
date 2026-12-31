//! Optional native entry point. Embedders keep control of their own executors.
use std::error::Error;
use std::io::Write;

use crate::App;

type Outcome = Result<(), Box<dyn Error>>;

/// Start the chosen contributors, run an optional async body, and finish
/// cleanup before returning a startup or application error. Output from the
/// default report goes to standard error. Use `main!(quiet)` to silence it.
///
/// `main!(with = my_module())` includes work declared by this application.
/// `main!(async |app| { ...; Ok(()) })` gives the body a borrowed `&App`.
/// The body can await an explicit service stop signal. The executor drives a
/// single future. Use `app!` to embed KoR in a runtime with its own I/O reactor.
#[macro_export]
macro_rules! main {
    (@run [$builder:expr] [$show:expr] $body:expr) => {
        fn main() -> ::std::result::Result<(), ::std::boxed::Box<dyn ::std::error::Error>> {
            $crate::__launch($builder.build()?, $show, $body)
        }
    };
    (@body $builder:tt $show:tt) => {
        $crate::main!(@run $builder $show async |_| Ok(()));
    };
    (@body $builder:tt $show:tt async $body:block) => {
        $crate::main!(@run $builder $show async |_| $body);
    };
    (@body $builder:tt $show:tt $body:expr $(,)?) => {
        $crate::main!(@run $builder $show $body);
    };
    (@compose $show:tt with = $module:expr $(, $($rest:tt)*)?) => {
        $crate::main!(@body [$crate::app!()?.with($module)] $show $($($rest)*)?);
    };
    (@compose $show:tt $($rest:tt)*) => {
        $crate::main!(@body [$crate::app!()?] $show $($rest)*);
    };
    (@$stage:ident $($rest:tt)*) => {
        compile_error!("expected kor::main!() or kor::main!(quiet, with = module(), async |app| { ... }) with any of those arguments omitted");
    };
    (quiet $(, $($rest:tt)*)?) => {
        $crate::main!(@compose [false] $($($rest)*)?);
    };
    ($($rest:tt)*) => {
        $crate::main!(@compose [true] $($rest)*);
    };
}

#[doc(hidden)]
pub fn __launch(mut app: App, show: bool, body: impl AsyncFnOnce(&App) -> Outcome) -> Outcome {
    fn announce(app: &App) -> Outcome {
        let report = app.banner()?;
        std::io::stderr().lock().write_all(report.as_bytes())?;
        Ok(())
    }

    futures_executor::block_on(async {
        if show && let Err(error) = announce(&app) {
            drop(body);
            app.shutdown().await;
            return Err(error);
        }
        app.launch(body).await
    })
}
