#![forbid(unsafe_code)]

use kor::report::{Banner, BootReport};
use kor::{LinqSource, Module};

fn render(report: &BootReport) -> String {
    let modules = &report.modules;
    let ours = modules
        .query(|m| m.version.is_some_and(|v| v == "1.2.3"))
        .count()
        .unwrap();
    let mut output = format!("{} modules, {ours} console\n", modules.len());
    for section in &report.sections {
        output.push_str(&section.text);
        output.push('\n');
    }
    output
}

pub struct Console;

pub fn module() -> Console {
    Console
}

impl From<Console> for Module {
    fn from(_: Console) -> Self {
        Module::new().package(kor::package!()).with(Banner(render))
    }
}

#[test]
fn an_embedder_can_render_without_starting_the_app() -> Result<(), kor::CompositionError> {
    let app = kor::App::builder()
        .with(Module::from(module()))
        .with(Module::new().with(kor::report::BootSection {
            title: "Queue",
            text: "Ready to import".into(),
        }))
        .build()?;
    assert_eq!(app.banner()?, "2 modules, 1 console\nReady to import\n");
    Ok(())
}
