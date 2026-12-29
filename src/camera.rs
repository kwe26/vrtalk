//! The computer's camera, for photographing pages (Windows Media Foundation). It is on only while a
//! [`Camera`] exists.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree};
use windows::core::{GUID, Result};

/// One picture, as rows of red, green, blue and opaque.
#[derive(Clone)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Picture {
    pub fn jpeg(&self) -> std::result::Result<Vec<u8>, String> {
        let rgb: Vec<u8> = self.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95)
            .encode(&rgb, self.width as u32, self.height as u32, image::ExtendedColorType::Rgb8)
            .map_err(|e| format!("The photo could not be kept: {e}"))?;
        Ok(out)
    }
}

#[derive(Default)]
struct Shared {
    latest: Mutex<Option<Picture>>,
    problem: Mutex<Option<String>>,
    stop: AtomicBool,
}

pub struct Camera {
    shared: Arc<Shared>,
}

/// Larger pictures than this only slow the preview down.
const MOST_PIXELS: u64 = 3840 * 2160;
const FIRST_VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

impl Camera {
    pub fn open(repaint: impl Fn() + Send + 'static) -> Camera {
        let shared = Arc::new(Shared::default());
        let mine = shared.clone();
        std::thread::spawn(move || {
            let result = unsafe { watch(&mine, &repaint) };
            if let Err(e) = result {
                *mine.problem.lock().unwrap() = Some(explain(&e));
                repaint();
            }
        });
        Camera { shared }
    }

    /// The newest picture, once.
    pub fn take(&self) -> Option<Picture> {
        self.shared.latest.lock().unwrap().take()
    }

    pub fn problem(&self) -> Option<String> {
        self.shared.problem.lock().unwrap().clone()
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
    }
}

fn explain(e: &windows::core::Error) -> String {
    match e.code() {
        MF_E_NOT_FOUND => "No camera was found. Choose a file instead.".into(),
        MF_E_HW_MFT_FAILED_START_STREAMING | MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED => "The camera is in use by another app.".into(),
        code if code.0 as u32 == 0x8007_0005 => "Windows does not allow the camera. Turn it on under Settings, Privacy & security, Camera.".into(),
        _ => format!("The camera could not be opened: {}", e.message()),
    }
}

unsafe fn watch(shared: &Shared, repaint: &impl Fn()) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let source = first_camera()?;
        let result = attributes().and_then(|a| MFCreateSourceReaderFromMediaSource(&source, &a)).and_then(|reader| read(&reader, shared, repaint));
        // This turns its light off.
        let _ = source.Shutdown();
        let _ = MFShutdown();
        result
    }
}

/// Lets the reader turn whatever the camera sends into plain pixels.
unsafe fn attributes() -> Result<IMFAttributes> {
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.ok_or_else(windows::core::Error::empty)?;
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        Ok(attributes)
    }
}

unsafe fn first_camera() -> Result<IMFMediaSource> {
    unsafe {
        let mut wanted = None;
        MFCreateAttributes(&mut wanted, 1)?;
        let wanted = wanted.ok_or_else(windows::core::Error::empty)?;
        wanted.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID)?;
        let (mut list, mut count) = (std::ptr::null_mut(), 0);
        MFEnumDeviceSources(&wanted, &mut list, &mut count)?;
        if list.is_null() {
            return Err(MF_E_NOT_FOUND.into());
        }
        // Taking each one out also releases it.
        let devices: Vec<IMFActivate> = std::slice::from_raw_parts_mut(list, count as usize).iter_mut().filter_map(Option::take).collect();
        CoTaskMemFree(Some(list as *const _));
        devices.first().ok_or(windows::core::Error::from(MF_E_NOT_FOUND))?.ActivateObject()
    }
}

unsafe fn size_of(kind: &IMFMediaType, key: &GUID) -> u64 {
    unsafe { kind.GetUINT64(key).unwrap_or(0) }
}

unsafe fn read(reader: &IMFSourceReader, shared: &Shared, repaint: &impl Fn()) -> Result<()> {
    unsafe {
        // The sharpest picture it offers at a bearable speed.
        let mut best: Option<(u64, IMFMediaType)> = None;
        for i in 0.. {
            let Ok(kind) = reader.GetNativeMediaType(FIRST_VIDEO, i) else { break };
            let (size, rate) = (size_of(&kind, &MF_MT_FRAME_SIZE), size_of(&kind, &MF_MT_FRAME_RATE));
            let pixels = (size >> 32) * (size & 0xffff_ffff);
            let slow = (rate >> 32) < 10 * (rate & 0xffff_ffff);
            if pixels > 0 && pixels <= MOST_PIXELS && !slow && best.as_ref().is_none_or(|b| pixels > b.0) {
                best = Some((pixels, kind));
            }
        }
        if let Some((_, kind)) = &best {
            reader.SetCurrentMediaType(FIRST_VIDEO, None, kind)?;
        }
        let plain = MFCreateMediaType()?;
        plain.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        plain.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(FIRST_VIDEO, None, &plain)?;

        let shape = || -> Result<(usize, usize, i32)> {
            let kind = reader.GetCurrentMediaType(FIRST_VIDEO)?;
            let size = kind.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
            Ok((w, h, kind.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(w as i32 * 4, |s| s as i32)))
        };
        let (mut width, mut height, mut stride) = shape()?;
        while !shared.stop.load(Ordering::SeqCst) {
            let (mut flags, mut sample) = (0u32, None);
            reader.ReadSample(FIRST_VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                (width, height, stride) = shape()?;
            }
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                break;
            }
            let Some(sample) = sample else { continue };
            let buffer: IMFMediaBuffer = sample.ConvertToContiguousBuffer()?;
            let (mut start, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut start, None, Some(&mut length))?;
            let picture = upright(std::slice::from_raw_parts(start, length as usize), width, height, stride);
            buffer.Unlock()?;
            if let Some(picture) = picture {
                *shared.latest.lock().unwrap() = Some(picture);
                repaint();
            }
        }
        Ok(())
    }
}

/// Windows' own order of colours, and sometimes of rows, made the usual one.
fn upright(bytes: &[u8], width: usize, height: usize, stride: i32) -> Option<Picture> {
    let step = stride.unsigned_abs() as usize;
    if width == 0 || step < width * 4 || bytes.len() < step * height {
        return None;
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let row = if stride < 0 { height - 1 - y } else { y } * step;
        for p in bytes[row..row + width * 4].chunks_exact(4) {
            rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }
    Some(Picture { width, height, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::Interface;

    #[test]
    fn rows_and_colours() {
        // Two pixels above each other: blue over red, stored from the bottom.
        let bytes = [0, 0, 255, 0, 255, 0, 0, 0];
        assert_eq!(upright(&bytes, 1, 2, -4).unwrap().rgba, [0, 0, 255, 255, 255, 0, 0, 255]);
        assert_eq!(upright(&bytes, 1, 2, 4).unwrap().rgba, [255, 0, 0, 255, 0, 0, 255, 255]);
        assert!(upright(&bytes, 1, 3, 4).is_none());
    }

    /// The reading of pictures, from a film instead of a camera, so that no camera has to be on:
    /// VRTALK_FILM is a video whose upper half is red and lower half blue.
    #[test]
    #[ignore = "needs a film"]
    fn reads_a_film() {
        let film = std::env::var("VRTALK_FILM").unwrap();
        let shared = Shared::default();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE).unwrap();
            let reader = MFCreateSourceReaderFromURL(&windows::core::HSTRING::from(film), &attributes().unwrap()).unwrap();
            read(&reader, &shared, &|| {}).unwrap();
        }
        let p = shared.latest.lock().unwrap().take().unwrap();
        println!("{}x{}", p.width, p.height);
        let at = |y: usize| &p.rgba[(y * p.width + p.width / 2) * 4..][..3];
        let (top, bottom) = (at(p.height / 4), at(p.height * 3 / 4));
        assert!(top[0] > 200 && top[2] < 60, "{top:?}");
        assert!(bottom[2] > 200 && bottom[0] < 60, "{bottom:?}");
    }

    /// Only looks for one; it is not turned on.
    #[test]
    #[ignore = "depends on the computer"]
    fn finds_cameras() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE).unwrap();
            let source = first_camera().unwrap();
            assert!(source.cast::<IMFMediaEventGenerator>().is_ok());
            source.Shutdown().unwrap();
        }
    }
}
