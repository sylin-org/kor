use kor::{CompositionError, Module, Setting, provide};

pub struct Development;
pub struct AllowLocal;
pub struct Destination(String);
pub struct Dispatch(pub String);
pub const WORKER: Setting<u16> = Setting::new("queue.worker", 1);

// A contributor supplies alternatives. Only the host opts into either one.
pub fn routes(reverse: bool) -> Result<Module, CompositionError> {
    let preview = provide(|_: &Development| Destination("preview".into()));
    let local = provide(|_: &AllowLocal, id: &u16| Destination(format!("worker-{id}")));
    let mut choices = [("preview", preview), ("local", local)];
    if reverse {
        choices.reverse();
    }
    let mut module = Module::new().with_named("worker", WORKER.offer())?;
    for (name, route) in choices {
        module = module.with_named(name, route)?;
    }
    Ok(module
        .select::<Destination>("local")
        .with(provide(|to: &Destination| Dispatch(to.0.clone()))))
}
