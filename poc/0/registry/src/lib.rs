#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::{App, Scoped, prelude::*};
use kor_data::{Database, Databases, Error, Outcome, Record, Store, manage, transaction};
use p1_allocation::{Allocation, AllocationId, Settings};
use std::future::IntoFuture;

pub use p1_allocation::{Layout, Origin, Origins, tenancy};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const REGISTRY: Store = Store::named("registry");

#[entity]
struct Company {
    id: i64,
    name: String,
    tier: String,
    location: Option<String>,
}

fn allocation_id(company: i64) -> std::result::Result<AllocationId, Error> {
    u64::try_from(company)
        .map(AllocationId)
        .map_err(|_| Error::Rejected(vec!["negative_company_id".into()]))
}

#[entity]
struct Membership {
    id: String,
    company: i64,
}

#[entity]
struct Tier {
    id: String,
    location: Option<String>,
    dedicated: Option<bool>,
}

impl Tier {
    fn settings(&self) -> Settings {
        Settings {
            store: self.location.clone().map(Store::new),
            layout: self.dedicated.map(|private| {
                if private {
                    Layout::Dedicated
                } else {
                    Layout::Shared
                }
            }),
        }
    }
}

/// The host's available resources are distinct from the registry's assignments.
#[entity]
struct Resource {
    id: String,
    exclusive_to: Option<i64>,
}

/// This handle belongs to the solution operator. Only Session travels to the product.
pub struct Registry {
    app: App,
    identify: fn(&str) -> Option<String>,
}

impl Registry {
    /// The solution must supply an identity authority. Refusal ends sign-in.
    pub async fn open(database: Database, identify: fn(&str) -> Option<String>) -> Result<Self> {
        let app = kor::app!(
            using = [
                manage::<Company>(),
                manage::<Membership>(),
                manage::<Tier>(),
                manage::<Resource>()
            ]
        )?
        .with(database.named(REGISTRY))
        .build()?;
        let stores = app.run(|stores: &Databases| stores.clone())?;
        let registry = stores.at(REGISTRY);
        app.scope(async {
            registry.make_available::<Company>().await?;
            registry.make_available::<Membership>().await?;
            registry.make_available::<Tier>().await?;
            registry.make_available::<Resource>().await
        })
        .await??;
        Ok(Self { app, identify })
    }

    /// Enable only in an explicitly selected local development host.
    #[cfg(feature = "development")]
    pub async fn development(database: Database) -> Result<Self> {
        Self::open(database, |name| Some(name.to_owned())).await
    }

    pub async fn resource(&self, store: &str, exclusive_to: Option<i64>) -> Result<()> {
        if let Some(id) = exclusive_to {
            allocation_id(id)?;
        }
        self.app
            .scope(
                Resource {
                    id: store.into(),
                    exclusive_to,
                }
                .insert(),
            )
            .await??;
        Ok(())
    }

    pub async fn tier(
        &self,
        name: &str,
        store: Option<&str>,
        layout: Option<Layout>,
    ) -> Result<()> {
        self.app
            .scope(
                Tier {
                    id: name.into(),
                    location: store.map(str::to_owned),
                    dedicated: layout.map(|mode| matches!(mode, Layout::Dedicated)),
                }
                .save(),
            )
            .await??;
        Ok(())
    }

    pub async fn onboard(&self, id: i64, name: &str, tier: &str, member: &str) -> Result<()> {
        allocation_id(id)?;
        let enrolled = self
            .app
            .scope(transaction(async {
                Tier::get(tier.to_owned()).require().await?;
                Company {
                    id,
                    name: name.into(),
                    tier: tier.into(),
                    location: None,
                }
                .insert()
                .await?;
                Membership {
                    id: member.into(),
                    company: id,
                }
                .insert()
                .await?;
                Ok(())
            }))
            .await??;
        match enrolled {
            Outcome::Committed(()) => Ok(()),
            Outcome::RolledBack(reason) => Err(reason.into()),
        }
    }

    pub async fn rename(&self, id: i64, name: &str) -> Result<()> {
        self.app
            .scope(async {
                let mut company = Company::get(id).require().await?;
                company.name = name.into();
                company.save().await?;
                Ok::<_, Error>(())
            })
            .await??;
        Ok(())
    }

    /// Assign a newly provisioned destination. Moving existing records is a separate operation.
    pub async fn assign(&self, id: i64, tier: &str, store: Option<&str>) -> Result<()> {
        self.app
            .scope(async {
                let mut company = Company::get(id).require().await?;
                company.tier = tier.into();
                company.location = store.map(str::to_owned);
                company.save().await?;
                Ok::<_, Error>(())
            })
            .await??;
        Ok(())
    }

    pub async fn login(&self, proof: &str) -> Result<Session> {
        let member = (self.identify)(proof).ok_or("identity refused")?;
        self.resolve(async { Ok(Membership::get(member).require().await?.company) })
            .await
    }

    /// An operator-authorized job retains a stable company ID, never the old route.
    pub async fn resume(&self, company: i64) -> Result<Session> {
        self.resolve(async { Ok(company) }).await
    }

    async fn resolve(
        &self,
        company: impl Future<Output = std::result::Result<i64, Error>> + Send,
    ) -> Result<Session> {
        let outcome = self
            .app
            .scope(transaction(async {
                let id = company.await?;
                let allocation = allocation_id(id)?;
                let company = Company::get(id).require().await?;
                let tier = Tier::get(company.tier).require().await?;
                let defaults = Tier::get("baseline".to_owned()).require().await?;
                let choice = Settings {
                    store: company.location.map(Store::new),
                    layout: None,
                }
                .resolve(tier.settings(), defaults.settings())
                .map_err(|_| Error::IncompleteCoverage)?;
                let grant = Resource::get(choice.store.name().to_owned())
                    .require()
                    .await?;
                let allowed = match choice.layout {
                    Layout::Shared => grant.exclusive_to.is_none(),
                    Layout::Dedicated => grant.exclusive_to == Some(id),
                };
                Ok(allowed.then(|| choice.grant(allocation)))
            }))
            .await??;
        match outcome {
            Outcome::Committed(allocation) => {
                Ok(Session(allocation.ok_or("unavailable assignment")?))
            }
            Outcome::RolledBack(reason) => Err(reason.into()),
        }
    }
}

pub struct Session(Allocation);

impl Session {
    pub fn origins(&self) -> Origins {
        self.0.origins()
    }

    pub fn run<F: IntoFuture>(&self, app: &App, work: F) -> Scoped<F::IntoFuture> {
        app.scope(work).with(self.0.clone())
    }
}
