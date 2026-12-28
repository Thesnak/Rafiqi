//! A film as a moving picture: twelve frames a second, at most 480 wide, over
//! and over. Windows reads the film, its imaging parts write the GIF.

use std::ffi::c_void;
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::{
    GUID_ContainerFormatGif, GUID_WICPixelFormat8bppIndexed, GUID_WICPixelFormat32bppBGR, IWICBitmapEncoder, IWICImagingFactory, IWICMetadataQueryWriter,
    WICBitmapDitherTypeErrorDiffusion, WICBitmapEncoderNoCache, WICBitmapPaletteTypeCustom,
};
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMF2DBuffer2, IMFAttributes, IMFMediaType, IMFSample, IMFSourceReader, MF2DBuffer_LockFlags_Read, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_MINIMUM_DISPLAY_APERTURE,
    MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_PD_DURATION, MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR,
    MF_VERSION, MFMediaType_Video, MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::StructuredStorage::{InitPropVariantFromBuffer, PROPVARIANT, PropVariantToUInt64};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HRESULT, HSTRING, Interface, PCSTR, PCWSTR, Result, s, w};

use crate::i18n::tr;
use crate::log;
use crate::render::picture;

/// Frames a second.
const RATE: i64 = 12;
/// A second in Windows' time: tenths of a microsecond.
const SECOND: i64 = 10_000_000;
/// A phone's clip "of a minute" runs a little over.
const LONGEST: i64 = 61 * SECOND;
const WIDEST: u32 = 480;
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// When each frame of a film this long is taken.
fn times(length: i64) -> Vec<i64> {
    let count = ((length * RATE + SECOND / 2) / SECOND).max(1);
    (0..count).map(|i| i * SECOND / RATE).collect()
}

/// How long frame `i` stays, in the hundredths of a second a GIF counts in: 8,
/// 8 and 9 in turn, so that twelve make a second.
fn delay(i: usize) -> u16 {
    let at = |i: usize| i * 100 / RATE as usize;
    (at(i + 1) - at(i)) as u16
}

/// The GIF's size for a film shown at `w` × `h`.
fn size(w: u32, h: u32) -> (u32, u32) {
    if w <= WIDEST {
        return (w, h);
    }
    (WIDEST, ((f64::from(h) * f64::from(WIDEST) / f64::from(w)).round() as u32).max(1))
}

/// The size every frame of a GIF has: the first one's.
fn target(kept: &mut Option<(u32, u32)>, shown: (u32, u32)) -> (u32, u32) {
    *kept.get_or_insert_with(|| size(shown.0, shown.1))
}

/// Gives each GIF frame, at its time in `times`, the picture then on screen:
/// the latest one at or before it, or the first. `next` reads the film's
/// pictures with their times; `show` takes one and the frames it fills, and
/// says whether to go on. An empty error: the film has no pictures.
fn each_picture<T, E>(
    times: &[i64],
    mut next: impl FnMut() -> std::result::Result<Option<(i64, T)>, E>,
    mut show: impl FnMut(&T, Range<usize>) -> std::result::Result<bool, E>,
) -> std::result::Result<bool, Option<E>> {
    let mut held = None;
    let mut n = 0;
    while n < times.len() {
        let coming = next().map_err(Some)?;
        // The frames that come before the next picture are the held one's.
        let end = match &coming {
            Some((at, _)) if held.is_some() => n + times[n..].partition_point(|t| t < at),
            Some(_) => n,
            None => times.len(),
        };
        if end > n {
            let Some(picture) = &held else { return Err(None) };
            if !show(picture, n..end).map_err(Some)? {
                return Ok(false);
            }
            n = end;
        }
        match coming {
            Some((_, picture)) => held = Some(picture),
            None => break,
        }
    }
    Ok(true)
}

/// Whether the lines that are seen lie inside a buffer of `len` bytes whose
/// top line starts at `first`, `pitch` bytes to the next.
fn holds(first: isize, pitch: isize, (left, top, w, h): (u32, u32, u32, u32), len: usize) -> bool {
    let width = (left as usize + w as usize) * 4;
    let inside = |y: u32| {
        let at = (y as isize).checked_mul(pitch).and_then(|step| step.checked_add(first));
        at.is_some_and(|at| at >= 0 && (at as usize).checked_add(width).is_some_and(|end| end <= len))
    };
    pitch.unsigned_abs() >= width && inside(top) && inside(top + h - 1)
}

/// The step from line to line of a buffer that doesn't say: what the media
/// type says, else what Windows says for RGB, else from the bottom up, as RGB
/// is in memory unless said otherwise.
fn stride_of(told: Option<u32>, asked: impl FnOnce() -> Option<i32>, width: u32) -> i32 {
    told.map(|s| s as i32).or_else(asked).unwrap_or(-(width as i32 * 4))
}

type Outcome = std::result::Result<(), String>;

/// Fills `out` (there already, and empty) with `from` as a GIF. An empty error
/// means it was stopped.
pub fn make(from: &Path, out: &Path, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Outcome {
    let done = Media::start().and_then(|media| {
        let done = run(&media, from, out, stop, progress);
        // Only now is everything that used it gone.
        media.end();
        done
    });
    done.unwrap_or_else(|e| {
        log::debug(&format!("gif: {e}"));
        Err(tr("This file couldn't be converted").into())
    })
}

/// Windows' media parts. They are asked for by name, not linked: Windows'
/// N editions come without them, and the app must still start there.
struct Media {
    shutdown: unsafe extern "system" fn() -> HRESULT,
    attributes: unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT,
    media_type: unsafe extern "system" fn(*mut Option<IMFMediaType>) -> HRESULT,
    reader: unsafe extern "system" fn(PCWSTR, *mut c_void, *mut Option<IMFSourceReader>) -> HRESULT,
    stride: unsafe extern "system" fn(u32, u32, *mut i32) -> HRESULT,
}

impl Media {
    fn start() -> Result<Media> {
        unsafe fn find(dll: PCWSTR, name: PCSTR) -> Result<unsafe extern "system" fn() -> isize> {
            unsafe {
                let dll = LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
                GetProcAddress(dll, name).ok_or_else(windows::core::Error::from_thread)
            }
        }
        unsafe {
            let (plat, read) = (w!("mfplat.dll"), w!("mfreadwrite.dll"));
            // Each is given the shape its documentation gives it.
            let startup: unsafe extern "system" fn(u32, u32) -> HRESULT = std::mem::transmute(find(plat, s!("MFStartup"))?);
            let media = Media {
                shutdown: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn() -> HRESULT>(find(plat, s!("MFShutdown"))?),
                attributes: std::mem::transmute(find(plat, s!("MFCreateAttributes"))?),
                media_type: std::mem::transmute(find(plat, s!("MFCreateMediaType"))?),
                reader: std::mem::transmute(find(read, s!("MFCreateSourceReaderFromURL"))?),
                stride: std::mem::transmute(find(plat, s!("MFGetStrideForBitmapInfoHeader"))?),
            };
            startup(MF_VERSION, 0).ok()?;
            Ok(media)
        }
    }

    fn end(&self) {
        if let Err(e) = unsafe { (self.shutdown)() }.ok() {
            log::debug(&format!("gif: {e}"));
        }
    }

    /// The film's pictures, one after another, as 32-bit colour.
    fn open(&self, file: &Path) -> Result<IMFSourceReader> {
        unsafe {
            let mut how = None;
            (self.attributes)(&mut how, 1).ok()?;
            let how = how.ok_or_else(windows::core::Error::empty)?;
            // The plain kind takes four times as long over each 1080p frame, and
            // leaves a phone's upright film lying down; this one turns it.
            how.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            let mut reader = None;
            (self.reader)(PCWSTR(HSTRING::from(file).as_ptr()), how.as_raw(), &mut reader).ok()?;
            let reader = reader.ok_or_else(windows::core::Error::empty)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            // Fails for a file with no picture track.
            reader.SetStreamSelection(VIDEO, true)?;
            self.ask(&reader, None)?;
            Ok(reader)
        }
    }

    /// Asks for the pictures at `size`; refused, for them as they are.
    fn ask_small(&self, reader: &IMFSourceReader, size: (u32, u32)) -> Result<()> {
        if let Err(e) = self.ask(reader, Some(size)) {
            log::debug(&format!("gif: {e}"));
            // A refusal leaves the reader half changed: it still says full
            // size, but hands out something else. Asking again repairs it.
            self.ask(reader, None)?;
        }
        Ok(())
    }

    /// Asks for 32-bit colour, at `size` with square points or as the film is.
    fn ask(&self, reader: &IMFSourceReader, size: Option<(u32, u32)>) -> Result<()> {
        unsafe {
            let mut want = None;
            (self.media_type)(&mut want).ok()?;
            let want = want.ok_or_else(windows::core::Error::empty)?;
            want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            want.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            if let Some((w, h)) = size {
                let two = |a: u32, b: u32| (u64::from(a) << 32) | u64::from(b);
                want.SetUINT64(&MF_MT_FRAME_SIZE, two(w, h))?;
                want.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, two(1, 1))?;
            }
            reader.SetCurrentMediaType(VIDEO, None, &want)
        }
    }
}

/// How the pictures lie in what the reader hands out.
#[derive(Clone, Copy)]
struct Shape {
    /// The whole frame, which may have an unseen edge (1088 lines for 1080).
    full: (u32, u32),
    /// The part that is seen: left, top, width, height.
    seen: (u32, u32, u32, u32),
    /// Where the next line is, for a buffer that doesn't say itself.
    stride: i32,
    /// How wide a point is shown, for one as high.
    aspect: f64,
}

impl Shape {
    fn of(media: &Media, reader: &IMFSourceReader) -> Result<Shape> {
        unsafe {
            let kind = reader.GetCurrentMediaType(VIDEO)?;
            let two = |v: u64| ((v >> 32) as u32, v as u32);
            let full = two(kind.GetUINT64(&MF_MT_FRAME_SIZE)?);
            let (across, down) = kind.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).map(two).unwrap_or((1, 1));
            // An MFVideoArea: two offsets (fraction, whole) and a size.
            let mut area = [0u8; 16];
            let seen = match kind.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut area, None) {
                Ok(()) => {
                    let whole = |at: usize| u32::from(u16::from_le_bytes([area[at], area[at + 1]]));
                    let long = |at: usize| u32::from_le_bytes([area[at], area[at + 1], area[at + 2], area[at + 3]]);
                    (whole(2), whole(6), long(8), long(12))
                }
                Err(_) => (0, 0, full.0, full.1),
            };
            let fits = |from: u32, len: u32, all: u32| len > 0 && from.checked_add(len).is_some_and(|end| end <= all);
            if !fits(seen.0, seen.2, full.0) || !fits(seen.1, seen.3, full.1) {
                return Err(windows::core::Error::empty());
            }
            let ask = || {
                let mut stride = 0;
                // RGB32 is known there by the number its name begins with.
                (media.stride)(MFVideoFormat_RGB32.data1, full.0, &mut stride).ok().ok().map(|()| stride)
            };
            let stride = stride_of(kind.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok(), ask, full.0);
            Ok(Shape { full, seen, stride, aspect: f64::from(across.max(1)) / f64::from(down.max(1)) })
        }
    }

    /// The size the film is shown at.
    fn shown(&self) -> (u32, u32) {
        let (_, _, w, h) = self.seen;
        (((f64::from(w) * self.aspect).round() as u32).max(1), h)
    }

    /// The seen part of a frame, its lines from the top down.
    fn pixels(&self, sample: &IMFSample) -> Result<Vec<u8>> {
        let (left, top, w, h) = self.seen;
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        // Copies from a top line and the step to the next.
        let mut copy = |first: *const u8, pitch: isize| {
            for y in top..top + h {
                // SAFETY: only called once `holds` has found these lines inside
                // the buffer.
                let line = unsafe { std::slice::from_raw_parts(first.offset(y as isize * pitch).add(left as usize * 4), w as usize * 4) };
                out.extend_from_slice(line);
            }
        };
        // Where the top line starts in a picture of this shape, standing on
        // its head when the step is backwards.
        let top_line = |pitch: isize| if pitch < 0 { pitch.unsigned_abs() * (self.full.1 as usize - 1) } else { 0 };
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            if let Ok(flat) = buffer.cast::<IMF2DBuffer2>() {
                let (mut first, mut pitch, mut start, mut len) = (std::ptr::null_mut(), 0, std::ptr::null_mut(), 0);
                flat.Lock2DSize(MF2DBuffer_LockFlags_Read, &mut first, &mut pitch, &mut start, &mut len)?;
                if holds(first as isize - start as isize, pitch as isize, self.seen, len as usize) {
                    copy(first, pitch as isize);
                }
                flat.Unlock2D()?;
            } else if let Ok(flat) = buffer.cast::<IMF2DBuffer>() {
                // It can't say where it starts: its length must fit the shape.
                let len = flat.GetContiguousLength()? as usize;
                let (mut first, mut pitch) = (std::ptr::null_mut(), 0);
                flat.Lock2D(&mut first, &mut pitch)?;
                let pitch = pitch as isize;
                let enough = len >= (left + w) as usize * 4 * (top + h) as usize;
                if enough && holds(top_line(pitch) as isize, pitch, self.seen, pitch.unsigned_abs() * self.full.1 as usize) {
                    copy(first, pitch);
                }
                flat.Unlock2D()?;
            } else {
                let (mut data, mut len) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut data, None, Some(&mut len))?;
                let pitch = self.stride as isize;
                if holds(top_line(pitch) as isize, pitch, self.seen, len as usize) {
                    copy(data.add(top_line(pitch)), pitch);
                }
                buffer.Unlock()?;
            }
        }
        if out.len() != w as usize * h as usize * 4 {
            return Err(windows::core::Error::empty());
        }
        Ok(out)
    }
}

/// A frame at the GIF's size.
fn fitted(wic: &IWICImagingFactory, shape: &Shape, sample: &IMFSample, kept: &mut Option<(u32, u32)>) -> Result<(u32, u32, Vec<u8>)> {
    let (_, _, w, h) = shape.seen;
    let (gw, gh) = target(kept, shape.shown());
    let px = shape.pixels(sample)?;
    let whole = unsafe { wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, &px)? };
    Ok((gw, gh, picture::scaled(wic, &whole.cast()?, gw, gh)?))
}

/// Why the frames ended early.
enum Halt {
    Stopped,
    Failed(windows::core::Error),
}

impl From<windows::core::Error> for Halt {
    fn from(e: windows::core::Error) -> Halt {
        Halt::Failed(e)
    }
}

fn run(media: &Media, from: &Path, out: &Path, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<Outcome> {
    let reader = media.open(from)?;
    let length = unsafe { PropVariantToUInt64(&reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)?)? };
    let length = i64::try_from(length).unwrap_or(i64::MAX);
    if length > LONGEST {
        return Ok(Err(tr("That film is too long for a GIF (one minute at most)").into()));
    }
    let wic = picture::factory()?;
    let mut shape = Shape::of(media, &reader)?;
    // Windows scaling the pictures as it reads them saves a quarter of the
    // time. Where it won't, they are scaled here.
    let (gw, gh) = size(shape.shown().0, shape.shown().1);
    if (gw, gh) != shape.shown() {
        media.ask_small(&reader, (gw, gh))?;
        shape = Shape::of(media, &reader)?;
    }
    let encoder = begin(&wic, out)?;
    let times = times(length);
    let stopped = || if stop.load(Ordering::Relaxed) { Err(Halt::Stopped) } else { Ok(()) };
    let mut start = None;
    let mut ended = false;
    // The film's next picture, with how its own bytes lie.
    let next = || {
        while !ended {
            stopped()?;
            let (mut flags, mut at, mut sample) = (0, 0, None);
            unsafe { reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample))? };
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Err(windows::core::Error::empty().into());
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                shape = Shape::of(media, &reader)?;
            }
            ended = flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0;
            if let Some(sample) = sample {
                return Ok(Some((at - *start.get_or_insert(at), (sample, shape))));
            }
        }
        Ok(None)
    };
    let mut kept = None;
    let show = |(sample, shape): &(IMFSample, Shape), frames: Range<usize>| {
        let (w, h, px) = fitted(&wic, shape, sample, &mut kept)?;
        for n in frames {
            stopped()?;
            add(&wic, &encoder, (w, h), &px, delay(n))?;
            progress((n + 1) as f32 / times.len() as f32);
        }
        Ok(true)
    };
    match each_picture(&times, next, show) {
        Ok(_) => {}
        Err(Some(Halt::Stopped)) => return Ok(Err(String::new())),
        Err(Some(Halt::Failed(e))) => return Err(e),
        // Not one picture in it.
        Err(None) => return Err(windows::core::Error::empty()),
    }
    unsafe { encoder.Commit()? };
    Ok(Ok(()))
}

/// A GIF that repeats for ever, ready for its frames.
fn begin(wic: &IWICImagingFactory, out: &Path) -> Result<IWICBitmapEncoder> {
    unsafe {
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(out), GENERIC_WRITE.0)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatGif, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let about = encoder.GetMetadataQueryWriter()?;
        bytes(&about, w!("/appext/Application"), b"NETSCAPE2.0")?;
        // Three bytes follow: the loop count's mark, the count (0: for ever),
        // and the end.
        bytes(&about, w!("/appext/Data"), &[3, 1, 0, 0, 0])?;
        Ok(encoder)
    }
}

fn bytes(meta: &IWICMetadataQueryWriter, name: PCWSTR, value: &[u8]) -> Result<()> {
    unsafe {
        let value = InitPropVariantFromBuffer(value.as_ptr().cast(), value.len() as u32)?;
        meta.SetMetadataByName(name, &value)
    }
}

/// One more frame from BGRA pixels, in the 256 colours that suit it best.
fn add(wic: &IWICImagingFactory, encoder: &IWICBitmapEncoder, (w, h): (u32, u32), px: &[u8], stays: u16) -> Result<()> {
    unsafe {
        let picture = wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, px)?;
        let colours = wic.CreatePalette()?;
        colours.InitializeFromBitmap(&picture, 256, false)?;
        let indexed = wic.CreateFormatConverter()?;
        indexed.Initialize(&picture, &GUID_WICPixelFormat8bppIndexed, WICBitmapDitherTypeErrorDiffusion, &colours, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut page, mut options) = (None, None);
        encoder.CreateNewFrame(&mut page, &mut options)?;
        let page = page.ok_or_else(windows::core::Error::empty)?;
        page.Initialize(options.as_ref())?;
        page.SetSize(w, h)?;
        let mut format = GUID_WICPixelFormat8bppIndexed;
        page.SetPixelFormat(&mut format)?;
        page.SetPalette(&colours)?;
        page.GetMetadataQueryWriter()?.SetMetadataByName(w!("/grctlext/Delay"), &PROPVARIANT::from(stays))?;
        page.WriteSource(&indexed, std::ptr::null())?;
        page.Commit()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;

    use windows::Media::Editing::{MediaClip, MediaComposition, MediaTrimmingPreference};
    use windows::Media::MediaProperties::{MediaEncodingProfile, VideoEncodingQuality};
    use windows::Media::Transcoding::TranscodeFailureReason;
    use windows::Storage::StorageFile;
    use windows::UI::Color;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Imaging::{IWICBitmapSource, IWICMetadataQueryReader, WICDecodeMetadataCacheOnDemand};
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToUInt16};
    use windows::core::{HSTRING, Interface, w};

    use super::super::convert::{How, Kind, Outcome, To, convert};
    use super::*;
    use crate::render::picture;

    const RED: Color = Color { A: 255, R: 220, G: 30, B: 30 };
    const BLUE: Color = Color { A: 255, R: 30, G: 30, B: 220 };

    /// A folder of the test's own, gone when the test ends.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            let dir = std::env::temp_dir().join(format!("np-gif-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }

        fn path(&self, name: &str) -> String {
            self.0.join(name).to_string_lossy().into_owned()
        }

        /// Every name in it, sorted.
        fn names(&self) -> Vec<String> {
            let mut all: Vec<String> = std::fs::read_dir(&self.0).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
            all.sort();
            all
        }

        /// A film of one colour after another, each for some milliseconds.
        fn film(&self, name: &str, size: (u32, u32), parts: &[(Color, u64)]) -> String {
            let film = MediaComposition::new().unwrap();
            for &(colour, ms) in parts {
                let length = windows::Foundation::TimeSpan { duration: ms as i64 * 10_000 };
                film.Clips().unwrap().Append(&MediaClip::CreateFromColor(colour, length).unwrap()).unwrap();
            }
            self.rendered(&film, name, size)
        }

        /// A quarter of a second of one still picture: red at the left, blue at
        /// the right.
        fn two_halves(&self, name: &str, (w, h): (u32, u32)) -> String {
            let px: Vec<u8> = (0..w * h).flat_map(|i| if i % w < w / 2 { [RED.B, RED.G, RED.R, 255] } else { [BLUE.B, BLUE.G, BLUE.R, 255] }).collect();
            let still = self.path("still.png");
            let wic = picture::factory().unwrap();
            std::fs::write(&still, picture::encode(&wic, w, h, &px, picture::Format::Png, 1.0).unwrap()).unwrap();
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(&still)).unwrap().join().unwrap();
            let length = windows::Foundation::TimeSpan { duration: SECOND / 4 };
            let film = MediaComposition::new().unwrap();
            film.Clips().unwrap().Append(&MediaClip::CreateFromImageFileAsync(&file, length).unwrap().join().unwrap()).unwrap();
            let made = self.rendered(&film, name, (w, h));
            std::fs::remove_file(still).unwrap();
            made
        }

        fn rendered(&self, film: &MediaComposition, name: &str, (w, h): (u32, u32)) -> String {
            let path = self.path(name);
            std::fs::write(&path, b"").unwrap();
            let how = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p).unwrap();
            let video = how.Video().unwrap();
            video.SetWidth(w).unwrap();
            video.SetHeight(h).unwrap();
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(&path)).unwrap().join().unwrap();
            let done = film.RenderToFileWithProfileAsync(&file, MediaTrimmingPreference::Precise, &how).unwrap().join().unwrap();
            assert_eq!(done, TranscodeFailureReason::None);
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Marks an MP4 as taken with the phone upright: its picture is to be
    /// shown turned a quarter.
    fn turn_film(file: &str, degrees: u32) {
        let mut b = std::fs::read(file).unwrap();
        let at = b.windows(4).position(|w| w == b"tkhd").expect("a video track");
        // Past the name: version and flags, then times, ids, layer and volume.
        let matrix = at + 4 + if b[at + 4] == 1 { 52 } else { 40 };
        // Where a point's right and down go, turned clockwise.
        let (a, b_, c, d) = match degrees {
            90 => (0, 1, -1, 0),
            180 => (-1, 0, 0, -1),
            _ => (0, -1, 1, 0),
        };
        let turned: [i32; 9] = [a * 0x1_0000, b_ * 0x1_0000, 0, c * 0x1_0000, d * 0x1_0000, 0, 0, 0, 0x4000_0000];
        for (i, v) in turned.iter().enumerate() {
            b[matrix + 4 * i..matrix + 4 * i + 4].copy_from_slice(&v.to_be_bytes());
        }
        std::fs::write(file, b).unwrap();
    }

    fn number(meta: &IWICMetadataQueryReader, query: windows::core::PCWSTR) -> u16 {
        unsafe {
            let mut v = PROPVARIANT::default();
            meta.GetMetadataByName(query, &mut v).unwrap();
            PropVariantToUInt16(&v).unwrap()
        }
    }

    struct Read {
        loops: bool,
        /// Size, delay and premultiplied BGRA pixels of every frame.
        frames: Vec<(u32, u32, u16, Vec<u8>)>,
    }

    fn read(gif: &str) -> Read {
        let wic = picture::factory().unwrap();
        let loops = std::fs::read(gif).unwrap().windows(16).any(|w| w == b"NETSCAPE2.0\x03\x01\x00\x00\x00");
        unsafe {
            let decoder = wic.CreateDecoderFromFilename(&HSTRING::from(gif), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap();
            let frames = (0..decoder.GetFrameCount().unwrap())
                .map(|i| {
                    let frame = decoder.GetFrame(i).unwrap();
                    let delay = number(&frame.GetMetadataQueryReader().unwrap(), w!("/grctlext/Delay"));
                    let (w, h, px) = picture::pixels(&wic, &frame.cast::<IWICBitmapSource>().unwrap(), u32::MAX).unwrap();
                    (w, h, delay, px)
                })
                .collect();
            Read { loops, frames }
        }
    }

    /// Whether the middle of a frame is about `c`: film colours drift a little.
    fn shows(frame: &(u32, u32, u16, Vec<u8>), c: Color) -> bool {
        let (w, h, _, px) = frame;
        let at = ((h / 2 * w + w / 2) * 4) as usize;
        [c.B, c.G, c.R].iter().enumerate().all(|(i, &v)| px[at + i].abs_diff(v) < 30)
    }

    fn run(film: &str) -> Outcome {
        convert(&[film.to_string()], Kind::Video, To::Gif, &How::Usual, &AtomicBool::new(false), &|_| {})
    }

    #[test]
    fn twelve_pictures_a_second() {
        assert_eq!((0..12).map(delay).map(u32::from).sum::<u32>(), 100);
        assert_eq!([delay(0), delay(1), delay(2), delay(3)], [8, 8, 9, 8]);
        let t = times(SECOND * 5 / 2);
        assert_eq!(t.len(), 30);
        assert_eq!((t[0], t[12]), (0, SECOND));
        assert!(t.iter().all(|&at| at < SECOND * 5 / 2) && t.is_sorted());
        assert_eq!(times(SECOND / 50), [0]);
    }

    /// Which of the film's pictures, taken at `stamps`, each GIF frame shows.
    fn shown(length: i64, stamps: &[i64]) -> Vec<usize> {
        let mut coming = stamps.iter().copied().enumerate();
        let mut out = Vec::new();
        let done = each_picture(
            &times(length),
            || Ok::<_, ()>(coming.next().map(|(i, at)| (at, i))),
            |&i, frames| {
                assert_eq!(frames.start, out.len());
                out.extend(frames.map(|_| i));
                Ok(true)
            },
        );
        assert_eq!(done, Ok(true));
        out
    }

    #[test]
    fn each_frame_shows_the_picture_on_screen_at_its_time() {
        // One picture for five seconds, then another.
        let gap = shown(6 * SECOND, &[0, 5 * SECOND]);
        assert!(gap[..60].iter().all(|&i| i == 0) && gap[60..].iter().all(|&i| i == 1) && gap.len() == 72, "{gap:?}");
        // Five a second: the one before, never the one to come.
        let five = shown(SECOND, &[0, 2, 4, 6, 8].map(|t| t * SECOND / 10));
        assert_eq!(five, [0, 0, 0, 1, 1, 2, 2, 2, 3, 3, 4, 4]);
        // Thirty a second.
        let thirty: Vec<i64> = (0..30).map(|i| i * SECOND / 30).collect();
        let half = |k: usize| k * 5 / 2;
        assert_eq!(shown(SECOND, &thirty), (0..12).map(half).collect::<Vec<_>>());
        // Before the first picture, the first; after the last, the last.
        assert_eq!(shown(SECOND / 2, &[SECOND / 4, SECOND / 3]), [0, 0, 0, 0, 1, 1]);
    }

    #[test]
    fn a_film_with_no_pictures_or_a_stop_ends_the_frames() {
        let none = each_picture(&times(SECOND), || Ok::<Option<(i64, ())>, ()>(None), |_, _| Ok(true));
        assert_eq!(none, Err(None));
        let mut at = 0;
        let film = || {
            at += SECOND;
            Ok::<_, ()>(Some((at, ())))
        };
        let stopped = each_picture(&times(SECOND), film, |_, _| Ok(false));
        assert_eq!(stopped, Ok(false));
    }

    #[test]
    fn later_frames_take_the_first_ones_size() {
        let mut kept = None;
        assert_eq!(target(&mut kept, (1920, 1080)), (480, 270));
        assert_eq!(target(&mut kept, (640, 640)), (480, 270));
    }

    #[test]
    fn lines_outside_the_buffer_are_not_read() {
        // 1920 x 1088 of which 1080 lines are seen.
        let seen = (0, 0, 1920, 1080);
        assert!(holds(0, 7680, seen, 7680 * 1080));
        assert!(!holds(0, 7680, seen, 7680 * 1080 - 1));
        // Lines too close together, or none apart.
        assert!(!holds(0, 7676, seen, 7680 * 1088) && !holds(0, 0, seen, 7680 * 1088));
        // Standing on its head: the first line is at the end.
        assert!(holds(7680 * 1079, -7680, seen, 7680 * 1080));
        assert!(!holds(7680 * 1078, -7680, seen, 7680 * 1080));
        assert!(!holds(-4, 7680, seen, 7680 * 1088));
        // A part to the right and lower down.
        assert!(holds(0, 32, (4, 2, 4, 2), 128) && !holds(0, 32, (5, 2, 4, 2), 128));
    }

    #[test]
    fn without_a_stride_windows_is_asked_and_else_it_is_bottom_up() {
        let not_asked = || panic!("the type said it");
        assert_eq!(stride_of(Some(-7680_i32 as u32), not_asked, 1920), -7680);
        assert_eq!(stride_of(Some(7680), not_asked, 1920), 7680);
        assert_eq!(stride_of(None, || Some(7680), 1920), 7680);
        assert_eq!(stride_of(None, || None, 1920), -7680);
    }

    #[test]
    fn never_wider_than_480_and_never_enlarged() {
        assert_eq!(size(1920, 1080), (480, 270));
        assert_eq!(size(1080, 1920), (480, 853));
        assert_eq!(size(320, 240), (320, 240));
        assert_eq!(size(10_000, 2), (480, 1));
    }

    #[test]
    fn a_film_becomes_a_moving_picture() {
        let t = Temp::new("moving");
        let film = t.film("a.mp4", (640, 360), &[(RED, 500), (BLUE, 500)]);
        let steps = std::sync::Mutex::new(Vec::new());
        let o = convert(&[film], Kind::Video, To::Gif, &How::Usual, &AtomicBool::new(false), &|p| steps.lock().unwrap().push(p));
        assert_eq!((o.made.len(), o.why.as_str()), (1, ""));
        assert!(o.made[0].ends_with("a.gif"));
        let got = read(&o.made[0]);
        assert!(got.loops);
        assert_eq!(got.frames.len(), 12);
        assert!(got.frames.iter().all(|f| (f.0, f.1) == (480, 270)));
        assert_eq!(got.frames.iter().map(|f| u32::from(f.2)).sum::<u32>(), 100);
        assert!(shows(&got.frames[1], RED) && shows(&got.frames[10], BLUE));
        let steps = steps.into_inner().unwrap();
        assert!(steps.len() >= 12 && steps.is_sorted(), "{steps:?}");
        assert_eq!(t.names(), ["a.gif", "a.mp4"]);
    }

    #[test]
    fn an_upright_phone_film_stays_upright() {
        let t = Temp::new("upright");
        // How large the film is, how far it is to be turned, the size then,
        // and the colour in each corner: top left, top right, bottom left,
        // bottom right. The large one is asked for small, turned as it is.
        for (stored, degrees, size, corners) in [
            ((1280, 720), 90, (480, 853), [RED, RED, BLUE, BLUE]),
            ((640, 360), 180, (480, 270), [BLUE, RED, BLUE, RED]),
            ((640, 360), 270, (360, 640), [BLUE, BLUE, RED, RED]),
        ] {
            let film = t.two_halves(&format!("{degrees}.mp4"), stored);
            turn_film(&film, degrees);
            let o = run(&film);
            assert_eq!((o.made.len(), o.why.as_str()), (1, ""), "{degrees}");
            let got = read(&o.made[0]);
            // No bars at the sides or top either.
            assert_eq!((got.frames[0].0, got.frames[0].1), size, "{degrees}");
            let (w, h, _, px) = &got.frames[0];
            for ((x, y), c) in [(2, 2), (w - 3, 2), (2, h - 3), (w - 3, h - 3)].into_iter().zip(corners) {
                let at = ((y * w + x) * 4) as usize;
                assert!([c.B, c.G, c.R].iter().enumerate().all(|(i, &v)| px[at + i].abs_diff(v) < 40), "{degrees} at {x},{y}: {:?}", &px[at..at + 3]);
            }
        }
    }

    #[test]
    fn a_refused_size_leaves_the_film_readable() {
        let t = Temp::new("refused");
        let film = t.film("a.mp4", (1280, 720), &[(RED, 250)]);
        let media = Media::start().unwrap();
        {
            let reader = media.open(std::path::Path::new(&film)).unwrap();
            media.ask_small(&reader, (100_000, 100_000)).unwrap();
            let shape = Shape::of(&media, &reader).unwrap();
            let mut sample = None;
            while sample.is_none() {
                // Without somewhere to put the flags and the time it refuses.
                let (mut flags, mut at) = (0, 0);
                unsafe { reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)).unwrap() };
            }
            assert_eq!(shape.shown(), (1280, 720));
            let px = shape.pixels(&sample.unwrap()).unwrap();
            let middle = (360 * 1280 + 640) * 4;
            assert!([RED.B, RED.G, RED.R].iter().enumerate().all(|(i, &v)| px[middle + i].abs_diff(v) < 30), "{:?}", &px[middle..middle + 3]);
        }
        media.end();
    }

    #[test]
    fn a_long_film_is_refused() {
        let t = Temp::new("long");
        let film = t.film("a.mp4", (64, 64), &[(RED, 62_000)]);
        let o = run(&film);
        assert_eq!(o.why, "That film is too long for a GIF (one minute at most)");
        assert!(o.made.is_empty());
        assert_eq!(t.names(), ["a.mp4"]);
    }

    #[test]
    fn a_phone_clip_of_a_minute_and_a_bit_is_taken() {
        let t = Temp::new("minute");
        let film = t.film("a.mp4", (64, 64), &[(RED, 60_500)]);
        let o = run(&film);
        assert_eq!((o.made.len(), o.why.as_str()), (1, ""));
    }

    #[test]
    fn a_stopped_gif_leaves_nothing() {
        let t = Temp::new("stopped");
        let film = t.film("a.mp4", (320, 240), &[(RED, 2000)]);
        let stop = AtomicBool::new(false);
        let steps = std::sync::atomic::AtomicU32::new(0);
        let o = convert(&[film], Kind::Video, To::Gif, &How::Usual, &stop, &|_| {
            steps.fetch_add(1, Ordering::Relaxed);
            stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(o, Outcome { stopped: true, ..Default::default() });
        // It didn't go on to the end first (the converter itself says 100% only then).
        assert_eq!(steps.load(Ordering::Relaxed), 1);
        assert_eq!(t.names(), ["a.mp4"]);
    }

    #[test]
    fn a_film_with_no_picture_is_said_so_plainly() {
        let t = Temp::new("sound-only");
        // Not a film at all.
        let bad = t.path("bad.mp4");
        std::fs::write(&bad, b"no film here").unwrap();
        // Half a second of silence, as an MP4 with a sound track only.
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + 44_100u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend([44_100u32, 88_200].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend(b"data");
        wav.extend(44_100u32.to_le_bytes());
        wav.extend(std::iter::repeat_n(0, 44_100));
        std::fs::write(t.path("tone.wav"), wav).unwrap();
        let made = convert(&[t.path("tone.wav")], Kind::Sound, To::M4a, &How::Usual, &AtomicBool::new(false), &|_| {}).made;
        let silent = t.path("silent.mp4");
        std::fs::rename(&made[0], &silent).unwrap();
        for film in [bad, silent] {
            let o = run(&film);
            assert_eq!(o.why, "This file couldn't be converted", "{film}");
            assert!(o.made.is_empty());
        }
        assert_eq!(t.names(), ["bad.mp4", "silent.mp4", "tone.wav"]);
    }

    /// How long a frame of a moving 1080p film takes (run with --ignored).
    #[test]
    #[ignore = "a measurement; renders a 1080p film of its own"]
    fn how_long_a_frame_of_a_1080p_film_takes() {
        let t = Temp::new("measure");
        // 10 s, a new busy picture every third of a second, so the film has
        // something to decode.
        let wic = picture::factory().unwrap();
        let film = MediaComposition::new().unwrap();
        for i in 0..30u32 {
            let px: Vec<u8> = (0..1080u32)
                .flat_map(|y| (0..1920u32).map(move |x| (x, y)))
                .flat_map(|(x, y)| [((x + i * 97) / 3) as u8, ((y + i * 41) / 2) as u8, ((x ^ y) / 8 + i * 13) as u8, 255])
                .collect();
            let path = t.path(&format!("{i}.png"));
            std::fs::write(&path, picture::encode(&wic, 1920, 1080, &px, picture::Format::Png, 1.0).unwrap()).unwrap();
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(&path)).unwrap().join().unwrap();
            let length = windows::Foundation::TimeSpan { duration: SECOND / 3 };
            film.Clips().unwrap().Append(&MediaClip::CreateFromImageFileAsync(&file, length).unwrap().join().unwrap()).unwrap();
        }
        let path = t.path("big.mp4");
        std::fs::write(&path, b"").unwrap();
        let how = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD1080p).unwrap();
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(&path)).unwrap().join().unwrap();
        film.RenderToFileWithProfileAsync(&file, MediaTrimmingPreference::Precise, &how).unwrap().join().unwrap();
        let since = std::time::Instant::now();
        let o = run(&path);
        let took = since.elapsed();
        assert_eq!((o.made.len(), o.why.as_str()), (1, ""));
        let n = read(&o.made[0]).frames.len();
        println!("{n} frames in {took:?}: {} ms a frame; {} KB", took.as_millis() / n as u128, std::fs::metadata(&o.made[0]).unwrap().len() / 1024);
    }
}
