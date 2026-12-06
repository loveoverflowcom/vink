use leptos::prelude::*;

use super::LoadError;
use crate::contract::collections::{PublicProjection, PublicRead};

pub(crate) type CollectionResult = Result<PublicProjection, LoadError>;
pub(crate) type PageKey = (u64, Option<String>);
pub(crate) type PageStamp = (u64, Option<[u8; 32]>);

/// The response can enter public hydration state. Keep the requested cursor out of it.
pub(crate) fn page_stamp((generation, cursor): &PageKey) -> PageStamp {
    use sha2::{Digest, Sha256};
    (
        *generation,
        cursor
            .as_ref()
            .map(|cursor| Sha256::digest(cursor.as_bytes()).into()),
    )
}

pub(crate) fn resource(
    read: PublicRead,
    page: Memo<PageKey>,
) -> Resource<(PageStamp, CollectionResult)> {
    let source = move || page.get();
    #[cfg(feature = "ssr")]
    {
        let port = use_context::<crate::server::SharedPublicReads>();
        Resource::new(source, move |key| {
            let port = port.clone();
            let read = read.clone();
            async move {
                let result = match port {
                    Some(port) => port.collections(read, key.1.clone()).await,
                    None => Err(LoadError::Unavailable),
                };
                (page_stamp(&key), result)
            }
        })
    }
    #[cfg(not(feature = "ssr"))]
    Resource::new(source, move |key| {
        let read = read.clone();
        super::browser(async move {
            let result = load(read, key.1.as_deref(), false).await;
            (page_stamp(&key), result)
        })
    })
}

#[cfg(feature = "browser")]
pub(crate) async fn refresh_reader(read: PublicRead, cursor: Option<&str>) -> CollectionResult {
    load(read, cursor, true).await
}

#[cfg(not(feature = "ssr"))]
async fn load(read: PublicRead, cursor: Option<&str>, retaining_reader: bool) -> CollectionResult {
    use crate::discovery::encode;
    match read {
        PublicRead::Author(handle) => public_get(
            &page_path(
                format!("/api/v1/authors/{}/collections", encode(&handle)),
                cursor,
            ),
            false,
        )
        .await
        .map(PublicProjection::List),
        PublicRead::Detail(id) => public_get(
            &page_path(format!("/api/v1/collections/{}", encode(&id)), cursor),
            false,
        )
        .await
        .map(PublicProjection::Detail),
        PublicRead::Reader { work, selected } => {
            let path = format!("/api/v1/works/{}/collections", encode(&work));
            if let Some(id) = selected {
                let context = format!("{path}/{}/context", encode(&id));
                match public_get(&context, retaining_reader).await {
                    Ok(Some(context)) => return Ok(PublicProjection::Context(context)),
                    Err(LoadError::Unavailable) if retaining_reader => {
                        return Err(LoadError::Unavailable);
                    }
                    Ok(None) | Err(_) => {}
                }
            }
            public_get(&page_path(path, cursor), retaining_reader)
                .await
                .map(PublicProjection::List)
        }
    }
}

#[cfg(not(feature = "ssr"))]
async fn public_get<T: serde::de::DeserializeOwned>(
    path: &str,
    retaining_reader: bool,
) -> Result<T, LoadError> {
    #[cfg(feature = "browser")]
    {
        use crate::contract::ApiError;
        super::http::no_store::<(), T>("GET", path, None, &[])
            .await
            .map_err(|error| match error {
                ApiError::NotFound => LoadError::NotFound,
                ApiError::Unauthenticated | ApiError::Forbidden if retaining_reader => {
                    LoadError::NotFound
                }
                ApiError::Invalid { field } if field.as_deref() == Some("cursor") => {
                    LoadError::Invalid(super::InvalidRead::RestartCursor)
                }
                _ => LoadError::Unavailable,
            })
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = (path, retaining_reader);
        Err(LoadError::Unavailable)
    }
}

#[cfg(any(not(feature = "ssr"), feature = "browser"))]
fn page_path(mut path: String, cursor: Option<&str>) -> String {
    if let Some(cursor) = cursor {
        path.push_str("?cursor=");
        path.push_str(&crate::discovery::encode(cursor));
    }
    path
}

#[cfg(feature = "browser")]
pub(crate) use owner::*;

#[cfg(feature = "browser")]
mod owner {
    use super::page_path;
    use crate::contract::{ApiError, author_works::AuthorWorkList, collections::*};
    use crate::discovery::encode;

    const OWNER: &str = "/api/v1/me/collections";

    pub(crate) async fn list(
        principal: &str,
        cursor: Option<&str>,
    ) -> Result<Page<Summary>, ApiError> {
        get(&page_path(OWNER.into(), cursor), principal).await
    }

    pub(crate) async fn detail(principal: &str, id: &str) -> Result<OwnerCollection, ApiError> {
        get(&format!("{OWNER}/{}", encode(id)), principal).await
    }

    pub(crate) async fn works(
        principal: &str,
        cursor: Option<&str>,
    ) -> Result<AuthorWorkList, ApiError> {
        let path = super::super::drafts_path("", crate::draft_list::DraftSort::Title, 24, cursor)
            .replacen("/api/v1/drafts?", "/api/v1/author/works?", 1);
        get(&path, principal).await
    }

    async fn get<T: serde::de::DeserializeOwned>(
        path: &str,
        principal: &str,
    ) -> Result<T, ApiError> {
        super::super::http::no_store::<(), T>(
            "GET",
            path,
            None,
            &[("x-vink-expected-principal", principal)],
        )
        .await
    }

    #[derive(Clone)]
    pub(crate) enum Change {
        Create(Metadata),
        Collection(String, Command),
    }

    pub(crate) async fn write(
        principal: &str,
        key: &str,
        change: &Change,
    ) -> Result<Receipt, ApiError> {
        let headers = [
            ("x-vink-expected-principal", principal),
            ("idempotency-key", key),
        ];
        match change {
            Change::Create(metadata) => {
                super::super::http::no_store("POST", OWNER, Some(metadata), &headers).await
            }
            Change::Collection(id, command) => {
                super::super::http::no_store(
                    "POST",
                    &format!("{OWNER}/{}/commands", encode(id)),
                    Some(command),
                    &headers,
                )
                .await
            }
        }
    }
}
