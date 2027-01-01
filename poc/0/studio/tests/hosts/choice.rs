//! The operator can ask for a proof even when the studio has no catalog.

use super::*;
use kor::App;
use kor_data::Error;
use p7_marketing::{Campaign, ReleaseError};

#[test]
fn a_missing_catalog_refuses_the_save_and_leaves_the_proof_usable() -> Test {
    let mut host = App::builder().build()?;
    block_on(host.launch(async |_| {
        let campaign = Campaign::new(HEADLINE);
        let input = original()?;
        let preview = campaign.poster(input.clone());
        let page = preview.render().await?;
        let Err(ReleaseError::Save(refused)) = campaign.render_and_save_original(input).await
        else {
            panic!("a missing catalog should refuse the artwork save")
        };
        assert!(matches!(refused.reason, Error::NoSource));
        let message = refused.to_string();
        for clue in ["Artwork", "No store", ".store(table)"] {
            assert!(message.contains(clue), "{message} omits {clue}");
        }
        assert_eq!(refused.proposal.image.title, preview.artwork.title);
        assert_eq!(
            refused.proposal.image.bytes.version(),
            preview.artwork.bytes.version()
        );
        let again = campaign.poster(refused.proposal.image).render().await?;
        assert!(again.as_bytes() == page.as_bytes());
        Test::Ok(())
    }))
}
