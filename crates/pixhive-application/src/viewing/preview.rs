use crate::{ids::PreviewId, loading::DecodedImage, ports::TabPreviewRequest};

/// Tab hover preview request/result state owned by the viewing model.
#[allow(dead_code)]
#[derive(Default)]
pub(super) struct PreviewState {
    pub(super) id: PreviewId,
    pub(super) request: Option<TabPreviewRequest>,
    pub(super) result: Option<DecodedImage>,
}

#[allow(dead_code)]
impl PreviewState {
    pub(super) fn take_result(&mut self) -> Option<DecodedImage> {
        self.result.take()
    }

    pub(super) fn accept(
        &mut self,
        id: u64,
        result: Result<DecodedImage, crate::error::ViewerError>,
    ) {
        if self.request.as_ref().is_some_and(|r| r.id == id) {
            self.result = result.ok();
        }
    }
}
