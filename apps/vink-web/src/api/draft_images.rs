//! The two calls that store one picture of a draft (WR-08): `POST …/images` reserves its place,
//! `PUT …/images/{asset}/content` carries the prepared bytes. The caller owns the abort signal of
//! each request, and [`crate::image_upload`] decides what an answer means.

use gloo_net::http::{Request, RequestBuilder, Response};
use percent_encoding::utf8_percent_encode;

use super::wire::{decode_response_with_error_code, encode_body};
use super::{DISCUSSION_ID, api_codec};
use crate::contract::proto::writing_pb;
use crate::contract::{DraftImage, DraftImageState, ReserveDraftImageRequest};
use crate::image_upload::Answer;

fn images_path(work: &str) -> String {
    format!(
        "/api/v1/drafts/{}/images",
        utf8_percent_encode(work, &DISCUSSION_ID)
    )
}

pub(crate) fn submitted_path(work: &str, revision: &str, asset: &str) -> String {
    format!(
        "/api/v1/works/{}/revisions/{}/images/{}/content",
        utf8_percent_encode(work, &DISCUSSION_ID),
        utf8_percent_encode(revision, &DISCUSSION_ID),
        utf8_percent_encode(asset, &DISCUSSION_ID)
    )
}

/// Where the signed-in author reads the bytes of one image linked to this draft.
pub(crate) fn content_path(work: &str, asset: &str) -> String {
    format!(
        "{}/{}/content",
        images_path(work),
        utf8_percent_encode(asset, &DISCUSSION_ID)
    )
}

pub(crate) async fn reserve(
    signal: &web_sys::AbortSignal,
    work: &str,
    command: &ReserveDraftImageRequest,
) -> Answer {
    let codec = api_codec();
    let Ok(body) = encode_body(codec, command) else {
        return Answer::Lost;
    };
    answer(
        Request::post(&images_path(work)),
        signal,
        codec.content_type(),
        js_sys::Uint8Array::from(body.as_slice()),
    )
    .await
}

/// The browser streams the blob, so the bytes never enter WASM memory.
pub(crate) async fn send(
    signal: &web_sys::AbortSignal,
    work: &str,
    asset: &str,
    mime: &str,
    bytes: &web_sys::Blob,
) -> Answer {
    let path = content_path(work, asset);
    answer(Request::put(&path), signal, mime, bytes.clone()).await
}

async fn answer(
    request: RequestBuilder,
    signal: &web_sys::AbortSignal,
    content_type: &str,
    body: impl Into<wasm_bindgen::JsValue>,
) -> Answer {
    let codec = api_codec();
    let request = request
        .abort_signal(Some(signal))
        .cache(web_sys::RequestCache::NoStore)
        .header("accept", codec.accept_header())
        .header("content-type", content_type)
        .body(body);
    let Ok(request) = request else {
        return Answer::Lost;
    };
    match request.send().await {
        Ok(response) => read(codec, response).await,
        Err(_) => Answer::Lost,
    }
}

async fn read(codec: super::wire::WireCodec, response: Response) -> Answer {
    let status = response.status();
    let content_type = response.headers().get("content-type");
    let retry_after = response
        .headers()
        .get("retry-after")
        .and_then(|seconds| seconds.trim().parse().ok());
    let Ok(body) = response.binary().await else {
        return Answer::Lost;
    };
    match decode_response_with_error_code::<DraftImage, writing_pb::DraftImage>(
        codec,
        status,
        content_type.as_deref(),
        &body,
    ) {
        Ok(DraftImage {
            asset_id, state, ..
        }) => match state {
            DraftImageState::Ready => Answer::Ready(asset_id),
            DraftImageState::AwaitingBytes => Answer::Awaiting(asset_id),
        },
        Err(_) if (200..300).contains(&status) => Answer::Lost,
        Err((_, code)) => {
            vink_web_auth::browser::report_refusal(status, code.as_deref());
            Answer::Refused {
                status,
                code,
                retry_after,
            }
        }
    }
}
