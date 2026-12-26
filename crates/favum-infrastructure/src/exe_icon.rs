use favum_application::loading::DecodedImage;
#[cfg(windows)]
use favum_application::loading::PixelOrder;
use std::{fmt, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ExeIconError {
    NotExecutable,
    #[cfg(not(windows))]
    UnsupportedEnvironment,
    LoadFailed,
    IconInfoFailed(String),
    NoColorIcon,
    InvalidDimensions,
    DcFailed,
    BitmapReadFailed,
}

impl fmt::Display for ExeIconError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotExecutable => f.write_str("not an executable file"),
            #[cfg(not(windows))]
            Self::UnsupportedEnvironment => {
                f.write_str("icon extraction unsupported on this platform")
            }
            Self::LoadFailed => f.write_str("failed to load icon"),
            Self::IconInfoFailed(e) => write!(f, "failed to read icon info: {e}"),
            Self::NoColorIcon => f.write_str("no color icon bitmap"),
            Self::InvalidDimensions => f.write_str("invalid icon dimensions"),
            Self::DcFailed => f.write_str("failed to create device context"),
            Self::BitmapReadFailed => f.write_str("failed to read icon bitmap pixels"),
        }
    }
}

pub(super) fn is_executable(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

pub(super) fn decode_icon(
    path: &Path,
    frame_w: u32,
    frame_h: u32,
) -> Result<DecodedImage, ExeIconError> {
    if !is_executable(path) {
        return Err(ExeIconError::NotExecutable);
    }
    #[cfg(windows)]
    {
        let target = frame_w.max(frame_h).clamp(32, 256);
        win::extract_icon(path, target)
    }
    #[cfg(not(windows))]
    {
        let _ = (frame_w, frame_h);
        Err(ExeIconError::UnsupportedEnvironment)
    }
}

#[cfg(windows)]
mod win {
    use super::{DecodedImage, PixelOrder};
    use std::{ffi::OsStr, mem::size_of, os::windows::ffi::OsStrExt, path::Path};
    use windows::{
        Win32::Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GetDIBits, GetObjectW, HBITMAP, HDC, HGDIOBJ,
        },
        Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW},
        Win32::UI::WindowsAndMessaging::{
            DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW,
        },
        core::PCWSTR,
    };

    struct IconGuard(HICON);
    impl Drop for IconGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: self.0 is an owned HICON returned by PrivateExtractIconsW or SHGetFileInfoW.
                unsafe {
                    let _ = DestroyIcon(self.0);
                }
            }
        }
    }

    struct BitmapGuard(HBITMAP);
    impl Drop for BitmapGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: self.0 is an owned HBITMAP returned by GetIconInfo.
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
                // SAFETY: self.0 is a memory DC created by CreateCompatibleDC.
                unsafe {
                    let _ = DeleteDC(self.0);
                }
            }
        }
    }

    fn wide_path(path: &Path) -> Vec<u16> {
        OsStr::new(dunce::simplified(path))
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn load_hicon(wide: &[u16], target_size: u32) -> Option<IconGuard> {
        if wide.len() <= 260 {
            let mut path_buf = [0u16; 260];
            path_buf[..wide.len()].copy_from_slice(wide);
            let mut hicon = HICON::default();
            let mut icon_id = 0u32;
            let size = i32::try_from(target_size).unwrap_or(256);
            // SAFETY: `path_buf` is NUL-terminated UTF-16 of length 260; output slices hold 1 element each.
            let extracted = unsafe {
                PrivateExtractIconsW(
                    &path_buf,
                    0,
                    size,
                    size,
                    Some(std::slice::from_mut(&mut hicon)),
                    Some(&mut icon_id),
                    0,
                )
            };
            if extracted > 0 && extracted != u32::MAX && !hicon.is_invalid() {
                return Some(IconGuard(hicon));
            }
        }

        let mut info = SHFILEINFOW::default();
        // SAFETY: `wide` is NUL-terminated UTF-16; `info` is valid writable memory with matching size.
        let ok = unsafe {
            SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                Default::default(),
                Some(&mut info),
                u32::try_from(size_of::<SHFILEINFOW>()).unwrap_or(0),
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if ok != 0 && !info.hIcon.is_invalid() {
            Some(IconGuard(info.hIcon))
        } else {
            None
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
        // SAFETY: `pixels` is sized for width * height * 4 bytes and `bi` describes that exact layout.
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
        if lines == 0 { None } else { Some(pixels) }
    }

    pub(super) fn extract_icon(
        path: &Path,
        target_size: u32,
    ) -> Result<DecodedImage, super::ExeIconError> {
        let wide = wide_path(path);
        let icon = load_hicon(&wide, target_size).ok_or(super::ExeIconError::LoadFailed)?;

        let mut icon_info = ICONINFO::default();
        // SAFETY: `icon.0` is a valid HICON and `icon_info` is writable.
        unsafe {
            GetIconInfo(icon.0, &mut icon_info)
                .map_err(|e| super::ExeIconError::IconInfoFailed(e.to_string()))?;
        }
        let color = BitmapGuard(icon_info.hbmColor);
        let mask = BitmapGuard(icon_info.hbmMask);

        let src_bmp = if !color.0.is_invalid() {
            color.0
        } else {
            return Err(super::ExeIconError::NoColorIcon);
        };

        let mut bmp = BITMAP::default();
        // SAFETY: `src_bmp` is a valid HBITMAP and `bmp` has exact size `size_of::<BITMAP>()`.
        let got = unsafe {
            GetObjectW(
                HGDIOBJ(src_bmp.0),
                i32::try_from(size_of::<BITMAP>()).unwrap_or(0),
                Some((&mut bmp as *mut BITMAP).cast()),
            )
        };
        if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
            return Err(super::ExeIconError::InvalidDimensions);
        }
        let width =
            u32::try_from(bmp.bmWidth).map_err(|_| super::ExeIconError::InvalidDimensions)?;
        let height =
            u32::try_from(bmp.bmHeight).map_err(|_| super::ExeIconError::InvalidDimensions)?;

        // SAFETY: Passing None creates a memory DC compatible with the current screen.
        let hdc = DcGuard(unsafe { CreateCompatibleDC(None) });
        if hdc.0.is_invalid() {
            return Err(super::ExeIconError::DcFailed);
        }

        let mut bgra = read_bgra_bitmap(hdc.0, src_bmp, width, height)
            .ok_or(super::ExeIconError::BitmapReadFailed)?;

        // Legacy icons may carry all-zero alpha and rely on the AND mask bitmap.
        if bgra.as_chunks::<4>().0.iter().all(|px| px[3] == 0)
            && !mask.0.is_invalid()
            && let Some(mask_bgra) = read_bgra_bitmap(hdc.0, mask.0, width, height)
        {
            for (dst, m) in bgra
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(mask_bgra.as_chunks::<4>().0.iter())
            {
                dst[3] = if m[0] == 0 && m[1] == 0 && m[2] == 0 {
                    255
                } else {
                    0
                };
            }
        }

        Ok(DecodedImage {
            size: [width as usize, height as usize],
            rgba: bgra,
            order: PixelOrder::Bgra,
            frames: Vec::new(),
            first_frame_delay_ms: 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_executable_matches_exe_case_insensitively() {
        assert!(is_executable(Path::new("app.exe")));
        assert!(is_executable(Path::new("APP.EXE")));
        assert!(!is_executable(Path::new("app.bat")));
        assert!(!is_executable(Path::new("app.png")));
        assert!(!is_executable(Path::new("exe")));
    }

    #[cfg(windows)]
    #[test]
    fn extract_icon_reads_system_executable() {
        let Some(root) = std::env::var_os("SystemRoot") else {
            return;
        };
        let notepad = Path::new(&root).join("System32").join("notepad.exe");
        if !notepad.is_file() {
            return;
        }
        let icon = decode_icon(&notepad, 96, 96).expect("notepad.exe icon should decode");
        assert!(icon.size[0] > 0 && icon.size[1] > 0);
        assert_eq!(icon.order, PixelOrder::Bgra);
        assert_eq!(icon.rgba.len(), icon.size[0] * icon.size[1] * 4);
    }
}
