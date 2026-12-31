//! The operator chooses an edition only after the studio is running.

use super::*;
use kor::{App, AppBuilder, CompositionError};
use kor_data::requires_writer;
use kor_marketing::Campaign;
use kor_media::library::{Artwork, ArtworkId};

#[derive(Clone, Copy)]
pub(super) enum Edition {
    Proof,
    SaveOriginal,
}

impl Edition {
    pub(super) async fn prepare(
        self,
        campaign: &Campaign,
        input: Picture,
    ) -> Test<(Image, Option<ArtworkId>)> {
        match self {
            Self::Proof => Ok((campaign.poster(input).render().await?, None)),
            Self::SaveOriginal => {
                let release = campaign.render_and_save_original(input).await?;
                Ok((release.page, Some(release.work.id)))
            }
        }
    }
}

pub(super) fn choices(host: AppBuilder) -> Result<AppBuilder, CompositionError> {
    Ok(host
        .with_named("proof", Edition::Proof)?
        .with_named(
            "original",
            requires_writer::<Artwork>(Edition::SaveOriginal),
        )?
        .defer::<Edition>())
}

pub(super) fn choose(host: &App, name: &str) -> Result<Edition, CompositionError> {
    Ok(host
        .select::<Edition>(name)?
        .bind(|edition: &Edition| *edition)?
        .run())
}

#[test]
fn a_deferred_request_is_checked_when_selected() -> Test {
    let mut host = choices(kor::app!(without = ["kor-marketing"])?)?.build()?;
    block_on(host.launch(async |app| {
        // No operation has been called and no picture has been opened.
        let Err(error) = choose(app, "original") else {
            panic!("selected a save without a writer")
        };
        let message = error.to_string();
        for clue in ["Edition", "Writer", "Artwork"] {
            assert!(message.contains(clue), "{message} omits {clue}");
        }
        assert!(choose(app, "unknown").is_err());
        let (_, id) = choose(app, "proof")?
            .prepare(&Campaign::new(HEADLINE), original()?)
            .await?;
        assert!(id.is_none());
        Test::Ok(())
    }))
}
