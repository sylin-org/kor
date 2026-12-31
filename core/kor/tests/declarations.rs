#![forbid(unsafe_code)]

use std::net::{Ipv4Addr, SocketAddrV4};

use kor::{App, CompositionError, Module};

struct Port(u16);

fn listener(port: u16) -> Module {
    Module::new().with(Port(port))
}

fn loopback(port: &Port) -> Module {
    Module::new().with(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port.0))
}

#[test]
fn a_consumer_can_use_an_inferred_type_and_offer_its_own_result() -> Result<(), CompositionError> {
    let app = App::new().with(listener(8080));
    let address = loopback(app.get()?);
    let app = app.with(address);
    assert_eq!(app.get::<SocketAddrV4>()?.port(), 8080);
    assert!(matches!(
        App::new().get::<Port>(),
        Err(CompositionError::MissingType(_))
    ));
    Ok(())
}

#[test]
fn reuse_preserves_the_definition_site_and_each_installation_site() -> Result<(), CompositionError>
{
    let first_line = line!() + 1;
    let first = App::new().with_named("public", listener(8080))?;
    let second_line = line!() + 1;
    let both = first.with_named("admin", listener(8081))?;
    let rows: Vec<_> = both.installations().collect();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0].name(), Some("public"));
    assert_eq!(rows[0].origin().line(), first_line);
    assert_eq!(rows[2].name(), Some("admin"));
    assert_eq!(rows[2].origin().line(), second_line);
    assert_eq!(rows[1].origin(), rows[3].origin());
    assert_ne!(rows[1].path(), rows[3].path());
    assert_ne!(rows[1].origin(), rows[0].origin());
    assert!(rows.iter().all(|i| i.origin().file() == file!()));
    assert_eq!(both.structure()[2].name.as_deref(), Some("admin"));
    assert!(matches!(
        both.get::<Port>(),
        Err(CompositionError::AmbiguousType(_))
    ));
    assert_eq!(both.named::<Module>("admin")?.get::<Port>()?.0, 8081);

    let reduced = App::new().with_named("public", listener(8080))?;
    assert_eq!(reduced.get::<Port>()?.0, 8080);
    assert!(matches!(
        reduced.named::<Module>("admin"),
        Err(CompositionError::MissingName(_))
    ));
    assert_eq!(reduced.installations().count(), 2);
    Ok(())
}

#[test]
fn duplicate_names_report_both_declarations_even_across_types() -> Result<(), CompositionError> {
    let one = line!() + 1;
    let app = App::new().with_named("http", listener(8080))?;
    let two = line!() + 1;
    let Err(error) = app.with_named("http", Port(80)) else {
        panic!("a named child was silently replaced");
    };
    let CompositionError::DuplicateName {
        name,
        first,
        second,
    } = &error
    else {
        panic!("{error}");
    };
    assert_eq!(name, "http");
    assert_eq!((first.file(), first.line()), (file!(), one));
    assert_eq!((second.file(), second.line()), (file!(), two));
    assert!(error.to_string().contains(&first.to_string()));
    assert!(error.to_string().contains(&second.to_string()));
    Ok(())
}

#[test]
fn names_belong_to_one_parent_and_never_fall_back() -> Result<(), CompositionError> {
    let gateway = |port| Module::new().with_named("http", Port(port));
    let app = App::new()
        .with_named("west", gateway(8001)?)?
        .with_named("east", gateway(8002)?)?
        .with_named("http", false)?;
    let west = app.named::<Module>("west")?;
    assert_eq!(west.named::<Port>("http")?.0, 8001);
    assert_eq!(app.named::<Module>("east")?.named::<Port>("http")?.0, 8002);
    assert!(matches!(
        app.named::<Port>("http"),
        Err(CompositionError::WrongType { .. })
    ));
    assert!(matches!(
        west.named::<Port>("HTTP"),
        Err(CompositionError::MissingName(_))
    ));
    assert!(matches!(
        gateway(80)?.with_named("http", Port(90)),
        Err(CompositionError::DuplicateName { .. })
    ));
    Ok(())
}
