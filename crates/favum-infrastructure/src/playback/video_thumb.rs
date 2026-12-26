use favum_application::loading::DecodedImage;
use favum_domain::media::is_video;
use std::path::Path;

pub(crate) fn decode_video_thumb(
    path: &Path,
    width: u32,
    height: u32,
) -> Result<DecodedImage, String> {
    if !is_video(path) {
        return Err("not a video file".into());
    }
    #[cfg(windows)]
    {
        let edge = width.max(height).clamp(32, 512);
        win::extract_thumbnail(path, edge)
    }
    #[cfg(not(windows))]
    {
        let _ = (width, height);
        Err("video thumbnails unavailable on this platform".into())
    }
}

#[cfg(windows)]
mod win {
    use favum_application::loading::DecodedImage;
    use std::{mem::size_of, path::Path};
    use windows::{
        Win32::{
            Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK, SIZE},
            Graphics::Gdi::{
                BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS,
                DeleteDC, DeleteObject, GetDIBits, GetObjectW, HBITMAP, HDC, HGDIOBJ,
            },
            System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            UI::Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
                SIIGBF_INCACHEONLY, SIIGBF_THUMBNAILONLY,
            },
        },
        core::HSTRING,
    };

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: Matches a successful CoInitializeEx on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    struct BitmapGuard(HBITMAP);
    impl Drop for BitmapGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: `self.0` is an owned HBITMAP returned by IShellItemImageFactory::GetImage.
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(self.0.0));
                }
            }
        }
    }

    struct DcGuard(HDC);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: `self.0` is a memory DC created by CreateCompatibleDC.
                unsafe {
                    let _ = DeleteDC(self.0);
                }
            }
        }
    }

    fn init_com() -> Result<ComGuard, String> {
        // SAFETY: Initializes COM for the current background worker thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(ComGuard(true))
        } else if hr == RPC_E_CHANGED_MODE {
            // Already initialized on this thread with a different apartment model.
            Ok(ComGuard(false))
        } else {
            Err("failed to initialize COM".into())
        }
    }

    fn read_bgra_bitmap(hdc: HDC, bitmap: HBITMAP, width: u32, height: u32) -> Option<Vec<u8>> {
        let byte_len = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?
            .checked_mul(4)?;
        let mut pixels = vec![0u8; byte_len];
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).ok()?,
                biWidth: i32::try_from(width).ok()?,
                // Negative height requests a top-down DIB.
                biHeight: -i32::try_from(height).ok()?,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: `pixels` holds width * height * 4 bytes and `bi` describes that exact layout.
        let lines = unsafe {
            GetDIBits(
                hdc,
                bitmap,
                0,
                height,
                Some(pixels.as_mut_ptr().cast()),
                &mut bi,
                DIB_RGB_COLORS,
            )
        };
        if lines == 0 {
            return None;
        }
        // Shell thumbnails may leave alpha zeroed on opaque frames.
        if pixels.as_chunks::<4>().0.iter().all(|px| px[3] == 0) {
            for px in pixels.as_chunks_mut::<4>().0.iter_mut() {
                px[3] = 255;
            }
        }
        Some(pixels)
    }

    pub(super) fn extract_thumbnail(path: &Path, edge: u32) -> Result<DecodedImage, String> {
        let _com = init_com()?;
        let simplified = HSTRING::from(dunce::simplified(path));
        // SAFETY: `simplified` is a valid UTF-16 HSTRING path.
        let factory: IShellItemImageFactory =
            unsafe { SHCreateItemFromParsingName(&simplified, None) }
                .map_err(|_| "failed to create shell thumbnail item".to_string())?;
        let side = i32::try_from(edge).unwrap_or(256);
        let size = SIZE { cx: side, cy: side };

        // Prefer already-cached thumbnails first; fall back to Shell generation if absent.
        let cache_flags = SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK | SIIGBF_INCACHEONLY;
        let gen_flags = SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK;
        // SAFETY: `factory` is a valid COM interface pointer and `size` is positive.
        let hbmp = unsafe {
            factory
                .GetImage(size, cache_flags)
                .or_else(|_| factory.GetImage(size, gen_flags))
        }
        .map_err(|_| "failed to retrieve video thumbnail".to_string())?;
        let bitmap = BitmapGuard(hbmp);

        let mut bmp = BITMAP::default();
        // SAFETY: `bitmap.0` is a valid HBITMAP and `bmp` has exact size `size_of::<BITMAP>()`.
        let got = unsafe {
            GetObjectW(
                HGDIOBJ(bitmap.0.0),
                i32::try_from(size_of::<BITMAP>()).unwrap_or(0),
                Some((&mut bmp as *mut BITMAP).cast()),
            )
        };
        if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
            return Err("failed to read video thumbnail dimensions".into());
        }
        let width = u32::try_from(bmp.bmWidth).map_err(|_| "invalid video thumbnail dimensions")?;
        let height =
            u32::try_from(bmp.bmHeight).map_err(|_| "invalid video thumbnail dimensions")?;

        // SAFETY: Passing None creates a memory DC compatible with the current screen.
        let hdc = DcGuard(unsafe { CreateCompatibleDC(None) });
        if hdc.0.is_invalid() {
            return Err("failed to create device context".into());
        }

        let bgra = read_bgra_bitmap(hdc.0, bitmap.0, width, height)
            .ok_or_else(|| "failed to read video thumbnail pixels".to_string())?;
        Ok(DecodedImage::bgra([width as usize, height as usize], bgra))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_video_thumb_rejects_non_video() {
        assert!(decode_video_thumb(Path::new("song.mp3"), 224, 224).is_err());
        assert!(decode_video_thumb(Path::new("image.jpg"), 224, 224).is_err());
    }
}
