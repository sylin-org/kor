#![forbid(unsafe_code)]

use kor::{App, CompositionError, Setting, provide};

#[test]
fn an_ordinary_function_can_mix_five_borrowed_inputs() -> Result<(), Box<dyn std::error::Error>> {
    struct Line(u32);
    struct Delivery(u32);
    struct Discount(u32);
    struct Tip(u32);
    const TAX: Setting<u32> = Setting::new("tax", 0);

    fn total(
        lines: Vec<&Line>,
        delivery: &Delivery,
        discount: Option<&Discount>,
        tip: Option<&Tip>,
        tax: &u32,
    ) -> u32 {
        lines.iter().map(|line| line.0).sum::<u32>() + delivery.0 + tax + tip.map_or(0, |t| t.0)
            - discount.map_or(0, |d| d.0)
    }

    let app = App::builder()
        .with(TAX.offer())
        .pin(TAX, 3)
        .with(Delivery(4))
        .with(Discount(2))
        .with_all([Line(10), Line(20)])
        .build()?;
    assert_eq!(app.run(total)?, 35);
    assert_eq!(app.bind(total)?.run(), 35);
    Ok(())
}

#[test]
fn all_twelve_provider_inputs_are_checked_and_passed_in_order() -> Result<(), CompositionError> {
    struct Channel<const N: usize>(u8);
    let frame =
        |a: &Channel<1>,
         b: &Channel<2>,
         c: &Channel<3>,
         d: &Channel<4>,
         e: &Channel<5>,
         f: &Channel<6>,
         g: &Channel<7>,
         h: &Channel<8>,
         i: &Channel<9>,
         j: &Channel<10>,
         k: &Channel<11>,
         l: &Channel<12>| { [a.0, b.0, c.0, d.0, e.0, f.0, g.0, h.0, i.0, j.0, k.0, l.0] };
    let base = || {
        App::builder()
            .with(provide(frame))
            .require::<[u8; 12]>()
            .with(Channel::<11>(11))
            .with(Channel::<10>(10))
            .with(Channel::<9>(9))
            .with(Channel::<8>(8))
            .with(Channel::<7>(7))
            .with(Channel::<6>(6))
            .with(Channel::<5>(5))
            .with(Channel::<4>(4))
            .with(Channel::<3>(3))
            .with(Channel::<2>(2))
            .with(Channel::<1>(1))
    };
    let Err(CompositionError::Requirement { cause, .. }) = base().build() else {
        panic!("the final channel is required");
    };
    assert!(
        matches!(*cause, CompositionError::MissingDependency { path }
        if path.last() == Some(&std::any::type_name::<Channel<12>>()))
    );
    let app = base().with(Channel::<12>(12)).build()?;
    assert_eq!(app.of::<[u8; 12]>().requirements().len(), 12);
    assert_eq!(
        app.bind(|values: &[u8; 12]| *values)?.run(),
        [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]
    );
    Ok(())
}
