#![forbid(unsafe_code)]
#![cfg(feature = "previews")]

use kor::{App, Module, ScopeError, provide};
use kor_media::previews::{self, Encoder, Error, Preview, Previews, limit};
use kor_media::{Image, ImageError};
use std::error::Error as _;

type Test = Result<(), Box<dyn std::error::Error>>;

const FAILING: Encoder = Encoder {
    format: "test/failure",
    encode: |_| Err(ImageError::IoError(std::io::Error::other("encoder failed"))),
};

#[test]
fn duplicate_visible_encoders_fail_at_build_even_without_a_renderer_call() {
    let result = App::builder()
        .with(FAILING)
        .with(previews::module())
        .with(FAILING)
        .build();
    let error = result.err().expect("duplicate encoder accepted");
    let cause = error.source().unwrap().downcast_ref::<Error>().unwrap();
    assert!(
        matches!(cause, Error::Duplicate { format: "test/failure", first, second } if first != second)
    );
}

#[test]
fn hidden_and_computed_offers_cannot_replace_an_absent_encoder() -> Test {
    let app = App::builder()
        .with(Module::new().local(FAILING))
        .with(provide(|| -> Encoder { panic!("dormant") }))
        .with(previews::module())
        .build()?;
    app.run(|p: &Previews| {
        assert!(p.encoders().is_empty());
        assert!(matches!(
            p.resolve(Preview::default()),
            Err(Error::NoEncoder)
        ));
        assert!(matches!(
            p.resolve(Preview::default().require(FAILING.format)),
            Err(Error::Unsupported(_))
        ));
    })?;
    Ok(())
}

#[test]
fn no_arbitrary_choice_or_retry_on_encoder_failure() -> Test {
    let other = Encoder {
        format: "test/other",
        encode: |_| panic!("unexpected fallback"),
    };
    for offers in [[other, FAILING], [FAILING, other]] {
        let app = App::builder()
            .with(Module::new().with_all(offers))
            .with(previews::module())
            .build()?;
        app.run(|p: &Previews| {
            assert!(matches!(
                p.resolve(Preview::default()),
                Err(Error::FormatRequired)
            ));
            let request = Preview::default().require(FAILING.format);
            assert!(matches!(
                p.resolve(request.clone().max_side(0)),
                Err(Error::ZeroSize)
            ));
            assert!(matches!(
                p.render(&Image::new_rgba8(1, 1), request),
                Err(Error::Image(ImageError::IoError(_)))
            ));
        })?;
    }
    Ok(())
}

#[test]
fn each_installed_limit_needs_its_own_fact_and_can_constrain_the_result() -> Test {
    struct Screen(u32);
    struct Bandwidth(u32);
    let host = || {
        App::builder()
            .with(previews::module())
            .with(FAILING)
            .with(limit(|s: &Screen| s.0))
            .with(limit(|b: &Bandwidth| b.0))
    };
    let check = |p: &Previews| p.resolve(Preview::default());
    assert!(matches!(
        host().context(Screen(512)).build()?.run(check)?,
        Err(Error::Scope(ScopeError::Missing { .. }))
    ));
    for (screen, bandwidth) in [(512, 128), (128, 512)] {
        let result = host()
            .context(Screen(screen))
            .context(Bandwidth(bandwidth))
            .build()?
            .run(check)??;
        assert_eq!(result.max_side, 128);
        assert_eq!(result.limits.len(), 2);
    }
    Ok(())
}

#[test]
fn a_failed_new_limit_does_not_replace_or_reuse_an_earlier_choice() -> Test {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};

    let width = Arc::new(AtomicU32::new(640));
    let app = App::builder()
        .with(previews::module())
        .with(FAILING)
        .with(limit(|size: &Arc<AtomicU32>| size.load(Ordering::Relaxed)))
        .context(width.clone())
        .build()?;
    let prepare = app.bind(|p: &Previews| p.prepare(Preview::default()))?;
    let fixed = prepare.run()?;
    width.store(0, Ordering::Relaxed);
    assert!(matches!(prepare.run(), Err(Error::ZeroSize)));
    width.store(320, Ordering::Relaxed);
    assert_eq!(prepare.run()?.decision().max_side, 320);
    assert_eq!(fixed.decision().max_side, 640);
    Ok(())
}
