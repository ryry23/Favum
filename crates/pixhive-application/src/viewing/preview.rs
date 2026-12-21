use crate::{
    ids::PreviewId,
    loading::DecodedImage,
    ports::{TabPreviewRequest, TabPreviewTarget},
};

/// Tab hover preview request/result state owned by the viewing model.
#[derive(Default)]
pub(super) struct PreviewState {
    pub(super) id: PreviewId,
    pub(super) request: Option<TabPreviewRequest>,
    pub(super) result: Option<DecodedImage>,
}

impl PreviewState {
    pub(super) fn update(
        &mut self,
        target: Option<TabPreviewTarget>,
        edge: u32,
    ) -> (Option<u64>, Option<Option<TabPreviewRequest>>) {
        let edge = edge.clamp(1, 512);
        if let Some(request) = &self.request {
            if Some(&request.target) == target.as_ref() && request.edge == edge {
                return (Some(request.id.get()), None);
            }
        } else if target.is_none() {
            return (None, None);
        }
        self.id = self.id.next();
        self.result = None;
        self.request = target.map(|target| TabPreviewRequest {
            id: self.id,
            target,
            edge,
        });
        let emitted = self.request.clone();
        (emitted.as_ref().map(|r| r.id.get()), Some(emitted))
    }

    pub(super) fn take_result(&mut self) -> Option<DecodedImage> {
        self.result.take()
    }

    pub(super) fn accept(
        &mut self,
        id: PreviewId,
        result: Result<DecodedImage, crate::error::ViewerError>,
    ) {
        if self.request.as_ref().is_some_and(|r| r.id == id) {
            self.result = result.ok();
        }
    }
}
