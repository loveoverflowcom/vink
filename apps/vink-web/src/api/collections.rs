use leptos::prelude::*;

use super::LoadError;
use crate::contract::collections::{PublicProjection, PublicRead};
#[cfg(not(feature = "ssr"))]
use crate::contract::proto::operations;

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
pub(crate) async fn refresh_public(read: PublicRead, cursor: Option<&str>) -> CollectionResult {
    load(read, cursor, true).await
}

#[cfg(not(feature = "ssr"))]
async fn load(read: PublicRead, cursor: Option<&str>, refreshing: bool) -> CollectionResult {
    use crate::discovery::encode;
    match read {
        PublicRead::Author(handle) => public_get(
            &operations::PRODUCT_COLLECTIONS_AUTHOR_LIST,
            &page_path(
                format!("/api/v1/authors/{}/collections", encode(&handle)),
                cursor,
            ),
            refreshing,
        )
        .await
        .map(PublicProjection::List),
        PublicRead::Detail(id) => public_get(
            &operations::PRODUCT_COLLECTIONS_PUBLIC_DETAIL,
            &page_path(format!("/api/v1/collections/{}", encode(&id)), cursor),
            refreshing,
        )
        .await
        .map(PublicProjection::Detail),
        PublicRead::Reader { work, selected } => {
            let path = format!("/api/v1/works/{}/collections", encode(&work));
            if let Some(id) = selected {
                let context = format!("{path}/{}/context", encode(&id));
                match public_get(
                    &operations::PRODUCT_COLLECTIONS_CONTEXT,
                    &context,
                    refreshing,
                )
                .await
                {
                    Ok(Some(context)) => return Ok(PublicProjection::Context(context)),
                    Err(LoadError::Unavailable) if refreshing => {
                        return Err(LoadError::Unavailable);
                    }
                    // The mounted Reader must remove revoked links before awaiting a fallback.
                    Ok(None) | Err(_) if refreshing => return Err(LoadError::NotFound),
                    Ok(None) | Err(_) => {}
                }
            }
            public_get(
                &operations::PRODUCT_COLLECTIONS_RELATED,
                &page_path(path, cursor),
                refreshing,
            )
            .await
            .map(PublicProjection::List)
        }
    }
}

#[cfg(not(feature = "ssr"))]
async fn public_get<T: super::wire::WireDecode>(
    meta: &'static operations::OperationMeta,
    path: &str,
    refreshing: bool,
) -> Result<T, LoadError> {
    #[cfg(feature = "browser")]
    {
        use crate::contract::ApiError;
        super::http::typed_no_store::<(), T>(
            super::wire::TypedCall::new(meta, super::api_codec()),
            path,
            None,
            &[],
        )
        .await
        .map_err(|error| match error {
            ApiError::NotFound => LoadError::NotFound,

            ApiError::Invalid { field } if field.as_deref() == Some("cursor") => {
                LoadError::Invalid(super::InvalidRead::RestartCursor)
            }
            // Reserve Unavailable on refresh for transport/service failures. Other
            // rejections must not preserve the last authorized representation.
            ApiError::Unauthenticated | ApiError::Forbidden | ApiError::ProfileGone
                if refreshing =>
            {
                LoadError::NotFound
            }
            error if refreshing && !super::temporary_read(&error) => {
                LoadError::Invalid(super::InvalidRead::Fallback)
            }
            _ => LoadError::Unavailable,
        })
    }
    #[cfg(not(feature = "browser"))]
    {
        let _ = (meta, path, refreshing);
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
    use crate::contract::proto::operations::{self, OperationMeta};
    use crate::contract::wire::{TypedCall, WireDecode, WireEncode};
    use crate::contract::{ApiError, author_works::AuthorWorkList, collections::*};
    use crate::discovery::encode;

    const OWNER: &str = "/api/v1/me/collections";

    pub(crate) async fn list(
        principal: &str,
        cursor: Option<&str>,
    ) -> Result<Page<OwnerListing>, ApiError> {
        get(
            &operations::PRODUCT_COLLECTIONS_OWNER_LIST,
            &page_path(OWNER.into(), cursor),
            principal,
        )
        .await
    }

    pub(crate) async fn detail(principal: &str, id: &str) -> Result<OwnerCollection, ApiError> {
        get(
            &operations::PRODUCT_COLLECTIONS_OWNER_DETAIL,
            &format!("{OWNER}/{}", encode(id)),
            principal,
        )
        .await
    }

    /// The owner's works for the add dialog: newest first, narrowed by the server's `q` search.
    pub(crate) async fn works(
        principal: &str,
        query: &str,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<AuthorWorkList, ApiError> {
        let path =
            super::super::drafts_path(query, crate::draft_list::DraftSort::Recent, limit, cursor)
                .replacen("/api/v1/drafts?", "/api/v1/author/works?", 1);
        get(
            &operations::PRODUCT_DRAFTS_LIST_AUTHOR_WORKS,
            &path,
            principal,
        )
        .await
    }

    async fn get<T: WireDecode>(
        meta: &'static OperationMeta,
        path: &str,
        principal: &str,
    ) -> Result<T, ApiError> {
        call::<(), T>(
            meta,
            path,
            None,
            &[("x-vink-expected-principal", principal)],
        )
        .await
    }

    async fn call<B: WireEncode, T: WireDecode>(
        meta: &'static OperationMeta,
        path: &str,
        body: Option<&B>,
        headers: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        super::super::http::typed_no_store(
            TypedCall::new(meta, super::super::api_codec()),
            path,
            body,
            headers,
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
                call(
                    &operations::PRODUCT_COLLECTIONS_CREATE,
                    OWNER,
                    Some(metadata),
                    &headers,
                )
                .await
            }
            Change::Collection(id, command) => {
                call(
                    &operations::PRODUCT_COLLECTIONS_CHANGE,
                    &format!("{OWNER}/{}/commands", encode(id)),
                    Some(command),
                    &headers,
                )
                .await
            }
        }
    }
}
