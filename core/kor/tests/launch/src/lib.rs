#![forbid(unsafe_code)]

use kor::report::BootSection;
use kor::{Lifecycle, Module, ModuleDescriptor, Scope, Status, acquire, managed};
use std::io;

struct Journal;

impl Lifecycle for Journal {
    fn status(&self) -> Status {
        panic!("listing loaded modules must leave health checks idle")
    }

    async fn shutdown(&self) {
        assert!(Scope::current().unwrap().is_closed());
        println!("closed");
    }
}

struct Input;

fn open() -> io::Result<Input> {
    if mode() == "bad-input" {
        // A real file cannot have a child. Exercise a failed startup acquisition.
        std::fs::File::open(std::env::current_exe()?.join("input"))?;
    }
    println!("started");
    Ok(Input)
}

pub fn mode() -> String {
    std::env::args().nth(1).unwrap_or_default()
}

pub fn module() -> Module {
    let module = Module::new()
        .describe(ModuleDescriptor {
            name: Some("Dispatch"),
            ..ModuleDescriptor::EMPTY
        })
        .local(managed(Journal))
        .with(acquire(open))
        .on_start::<Input>();
    if mode() == "invalid" {
        module.require::<u32>()
    } else if mode() == "ambiguous" {
        let banner = || kor::report::Banner(|_| panic!("no renderer was selected"));
        module.with(banner()).with(banner())
    } else if mode() == "section" {
        module.with(BootSection {
            title: "Operations",
            text: "Import".into(),
        })
    } else {
        module
    }
}
