//! Product presentation adapter for the shared, closed CommonMark renderer.
pub(super) use vink_patterns::markdown::Markdown;
pub(crate) use vink_patterns::markdown::excerpt;
pub(crate) use vink_patterns::markdown::render_comment;

impl From<&crate::editor::StoredPicture> for vink_patterns::markdown::StoredPicture {
    fn from(image: &crate::editor::StoredPicture) -> Self {
        Self {
            asset: image.asset.clone(),
            url: image.url.clone(),
            width: image.width,
            height: image.height,
        }
    }
}
