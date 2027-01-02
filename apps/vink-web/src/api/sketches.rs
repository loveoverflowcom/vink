//! Fresh per visit. A detail is never persisted in the Work cache.
use super::LoadError;
use crate::contract::sketches::Page;
use leptos::prelude::*;

/// Both the reader and the optional writing prompt require a fresh public revision.
#[cfg(not(feature = "ssr"))]
pub(crate) async fn detail(id: &str) -> Result<crate::contract::sketches::Detail, LoadError> {
    let id = vink_public_url::canonical_uuid(id).ok_or(LoadError::NotFound)?;
    let detail = super::public_typed_get(
        &crate::contract::proto::operations::PRODUCT_SKETCHES_DETAIL,
        format!("/api/v1/sketches/{id}"),
    )
    .await?;
    crate::sketches::readable(&id, &detail)
        .then_some(detail)
        .ok_or(LoadError::Unavailable)
}

pub(crate) fn resource(id: String) -> Resource<Result<Page, LoadError>> {
    #[cfg(feature = "ssr")]
    {
        let seed = use_context::<crate::server::SketchSeed>();
        Resource::new(
            || (),
            move |()| {
                let read = seed
                    .clone()
                    .ok_or(LoadError::NotFound)
                    .and_then(|seed| seed.0)
                    .and_then(|page| {
                        crate::sketches::readable(&id, &page.0)
                            .then_some(page)
                            .ok_or(LoadError::Unavailable)
                    });
                std::future::ready(read)
            },
        )
    }
    #[cfg(not(feature = "ssr"))]
    Resource::new(
        || (),
        move |()| {
            let id = id.clone();
            super::browser(async move {
                use crate::contract::{proto::operations, sketches::List};
                let detail = detail(&id).await?;
                let id = &detail.link.id;
                // Related titles are optional. An unavailable list cannot block reading.
                let related = super::public_typed_get::<List>(
                    &operations::PRODUCT_SKETCHES_LIST,
                    "/api/v1/sketches".into(),
                )
                .await
                .map(|list| {
                    list.sketches
                        .into_iter()
                        .map(|s| s.link)
                        .filter(|s| &s.id != id && crate::sketches::link_is_valid(s))
                        .take(2)
                        .collect()
                })
                .unwrap_or_default();
                Ok((detail, related))
            })
        },
    )
}

pub(crate) fn list_resource() -> Resource<Result<crate::contract::sketches::List, LoadError>> {
    #[cfg(feature = "ssr")]
    {
        let seed = use_context::<crate::server::SketchListSeed>();
        Resource::new(
            || (),
            move |()| {
                std::future::ready(
                    seed.clone()
                        .ok_or(LoadError::Unavailable)
                        .and_then(|seed| seed.0),
                )
            },
        )
    }
    #[cfg(not(feature = "ssr"))]
    Resource::new(
        || (),
        move |()| {
            super::browser(super::public_typed_get(
                &crate::contract::proto::operations::PRODUCT_SKETCHES_LIST,
                "/api/v1/sketches".into(),
            ))
        },
    )
}
