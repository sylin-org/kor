//! Methods local to this consumer. All three paths call the same value operations.

use super::{Brief, Check, Print, timed};
use kor_data::{Record, Tracked};
use kor_media::{Image, library::Picture};
use p7_marketing::Campaign;
use p7_poster::Poster;

impl Brief {
    pub fn poster(&self, input: Picture) -> Poster {
        Campaign::new(&self.headline).poster(input)
    }

    pub async fn generate_poster(&self, artist: &impl kor_ai::Answer) -> Check<Poster> {
        let icon = timed("draw", p6_illustrator::draw(artist, &self.subject)).await?;
        let input = timed("encode original", async {
            Picture::encode(&self.subject, &icon)
        })
        .await?;
        Ok(self.poster(input))
    }
}

pub async fn save_print(page: &Image, title: &str) -> Check<Print> {
    let picture = timed("encode print", async { Picture::encode(title, page) }).await?;
    Ok(timed("save", picture.save()).await?)
}

// Control for callers who just want to name a reusable sequence.
pub async fn print(id: i64, picture: Picture, title: &str) -> Check<Print> {
    let brief = timed("read", Brief::require(id)).await?;
    let poster = brief.poster(picture);
    let page = timed("render", poster.render()).await?;
    save_print(&page, title).await
}

pub async fn generate_print(id: i64, artist: &impl kor_ai::Answer, title: &str) -> Check<Print> {
    let brief = timed("read", Brief::require(id)).await?;
    let poster = brief.generate_poster(artist).await?;
    let page = timed("render", poster.render()).await?;
    save_print(&page, title).await
}

// Optional forwarding. No blanket conversion of an Option or a tracked edit.
pub trait Design: Future<Output = Result<Tracked<Brief>, kor_data::Error>> + Sized {
    async fn poster(self, picture: Picture) -> Check<Poster> {
        Ok(timed("read", self).await?.poster(picture))
    }

    async fn generate_poster(self, artist: &impl kor_ai::Answer) -> Check<Poster> {
        timed("read", self).await?.generate_poster(artist).await
    }
}

impl<F> Design for F where F: Future<Output = Result<Tracked<Brief>, kor_data::Error>> {}

pub trait Render: Future<Output = Check<Poster>> + Sized {
    async fn render(self) -> Check<Image> {
        let poster = self.await?;
        Ok(timed("render", poster.render()).await?)
    }
}

impl<F> Render for F where F: Future<Output = Check<Poster>> {}

pub trait PrintPage<E>: Future<Output = Result<Image, E>> + Sized
where
    E: Into<Box<dyn std::error::Error>>,
{
    async fn save_print(self, title: &str) -> Check<Print> {
        let page = self.await.map_err(Into::into)?;
        save_print(&page, title).await
    }
}

impl<F, E> PrintPage<E> for F
where
    F: Future<Output = Result<Image, E>>,
    E: Into<Box<dyn std::error::Error>>,
{
}
