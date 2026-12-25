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

pub(super) struct PreviewUpdate {
    pub(super) id: Option<PreviewId>,
    pub(super) effect: Option<Option<TabPreviewRequest>>,
}

impl PreviewState {
    pub(super) fn update_ref(
        &mut self,
        target: Option<(&std::path::Path, &std::path::Path, Option<u32>)>,
        edge: u32,
    ) -> PreviewUpdate {
        let edge = edge.clamp(1, 512);
        if let Some(request) = &self.request {
            if let Some((root, path, frame)) = target
                && request.target.root.as_path() == root
                && request.target.path.as_path() == path
                && request.target.frame == frame
                && request.edge == edge
            {
                return PreviewUpdate {
                    id: Some(request.id),
                    effect: None,
                };
            }
        } else if target.is_none() {
            return PreviewUpdate {
                id: None,
                effect: None,
            };
        }
        self.id = self.id.next();
        self.result = None;
        self.request = target.map(|(root, path, frame)| TabPreviewRequest {
            id: self.id,
            target: TabPreviewTarget {
                root: root.to_path_buf(),
                path: path.to_path_buf(),
                frame,
            },
            edge,
        });
        let emitted = self.request.clone();
        PreviewUpdate {
            id: emitted.as_ref().map(|r| r.id),
            effect: Some(emitted),
        }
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
