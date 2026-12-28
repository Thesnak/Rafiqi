//! Files into other formats, next to the originals, which stay as they are.

use std::fs::OpenOptions;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::core::HSTRING;

use super::documents::{self, Engine, WorkDir};
use super::office::Made;
use super::crop::{Edit, cut};
use super::pdf::{self, Page};
use super::pdfdoc::{self, Doc, Trouble};
use super::{News, gif, media, pages, zip};
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net;
use crate::render::picture;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Picture,
    Sound,
    Video,
    Document,
    Pdf,
    Sheet,
    Slides,
    /// Files and folders of every sort, as the ZIP takes them.
    Any,
}

impl Kind {
    /// Converted by Office, or from a PDF.
    pub fn is_document(self) -> bool {
        !matches!(self, Kind::Picture | Kind::Sound | Kind::Video | Kind::Any)
    }
}

pub const SOUND: [&str; 9] = ["mp3", "m4a", "wav", "flac", "wma", "aac", "ogg", "opus", "amr"];
pub const VIDEO: [&str; 10] = ["mp4", "mov", "mkv", "avi", "wmv", "webm", "m4v", "3gp", "mts", "mpg"];

pub const DOCUMENT: [&str; 7] = ["docx", "doc", "docm", "dotx", "rtf", "odt", "txt"];
pub const SHEET: [&str; 6] = ["xlsx", "xls", "xlsm", "xlsb", "ods", "csv"];
pub const SLIDES: [&str; 6] = ["pptx", "ppt", "pptm", "ppsx", "pps", "odp"];

/// Every ending that can be converted.
pub fn endings() -> impl Iterator<Item = &'static str> {
    let of = |l: &'static [&'static str]| l.iter().copied();
    of(&picture::ENDINGS).chain(of(&SOUND)).chain(of(&VIDEO)).chain(of(&DOCUMENT)).chain(of(&SHEET)).chain(of(&SLIDES)).chain(["pdf"])
}

/// What a file can be made into.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    Png,
    Jpg,
    Pdf,
    Bmp,
    Tiff,
    Mp4,
    /// A smaller film: 720 lines.
    Mp4Small,
    Mp3,
    M4a,
    Wav,
    Flac,
    Docx,
    Rtf,
    Txt,
    Xlsx,
    /// A file for each sheet.
    Csv,
    Pptx,
    /// A picture with each side half as long.
    Half,
    /// A picture in fewer bytes.
    Smaller,
    /// A picture in black and white.
    Gray,
    /// A picture without what the camera noted about it.
    Clean,
    /// A part of a picture, in the size and quality asked for (`How::Edit`).
    Edit,
    /// Several PDFs as one.
    Merge,
    /// A PDF of each page.
    Split,
    /// The pages asked for (`How::Pages`).
    Pages,
    /// A film as a moving picture.
    Gif,
    Zip,
}

impl To {
    pub fn label(self) -> &'static str {
        match self {
            To::Png => "PNG",
            To::Jpg => "JPG",
            To::Pdf => "PDF",
            To::Bmp => "BMP",
            To::Tiff => "TIFF",
            To::Mp4 => "MP4",
            To::Mp4Small => "MP4 720p",
            To::Mp3 => "MP3",
            To::M4a => "M4A",
            To::Wav => "WAV",
            To::Flac => "FLAC",
            To::Docx => "Word",
            To::Rtf => "RTF",
            To::Txt => crate::i18n::tr("Text"),
            To::Xlsx => "Excel",
            To::Csv => "CSV",
            To::Pptx => "PowerPoint",
            To::Half => crate::i18n::tr("Half size"),
            To::Smaller => crate::i18n::tr("Smaller file"),
            To::Gray => crate::i18n::tr("Black and white"),
            To::Clean => crate::i18n::tr("No photo details"),
            To::Edit => crate::i18n::tr("Crop and size"),
            To::Merge => crate::i18n::tr("One PDF"),
            To::Split => crate::i18n::tr("Page by page"),
            To::Pages => crate::i18n::tr("Choose pages"),
            To::Gif => "GIF",
            To::Zip => "ZIP",
        }
    }

    /// Whether the user is asked for more before it is made.
    pub fn asks(self) -> bool {
        matches!(self, To::Edit | To::Pages)
    }

    /// The ending of what it makes. Empty where the file and its pixels say
    /// (`kept_format`).
    pub fn ending(self) -> &'static str {
        match self {
            To::Png => "png",
            To::Jpg => "jpg",
            To::Pdf | To::Merge | To::Split | To::Pages => "pdf",
            To::Bmp => "bmp",
            To::Tiff => "tiff",
            To::Mp4 | To::Mp4Small => "mp4",
            To::Mp3 => "mp3",
            To::M4a => "m4a",
            To::Wav => "wav",
            To::Flac => "flac",
            To::Docx => "docx",
            To::Rtf => "rtf",
            To::Txt => "txt",
            To::Xlsx => "xlsx",
            To::Csv => "csv",
            To::Pptx => "pptx",
            To::Half | To::Gray | To::Clean | To::Edit => "",
            To::Smaller => "jpg",
            To::Gif => "gif",
            To::Zip => "zip",
        }
    }
}

/// "holiday.png", or "4 pictures".
pub fn called(kind: Kind, files: &[String]) -> String {
    use crate::i18n::trf;
    let n = &files.len();
    match kind {
        _ if files.len() == 1 => Path::new(&files[0]).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        Kind::Picture => trf("{} pictures", &[n]),
        Kind::Sound => trf("{} sound files", &[n]),
        Kind::Video => trf("{} videos", &[n]),
        Kind::Document => trf("{} documents", &[n]),
        Kind::Pdf => trf("{} PDFs", &[n]),
        Kind::Sheet => trf("{} spreadsheets", &[n]),
        Kind::Slides => trf("{} presentations", &[n]),
        Kind::Any => trf("{} files", &[n]),
    }
}

/// What the user was asked for, where a choice asks (`To::asks`).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum How {
    #[default]
    Usual,
    /// As typed: "1-3, 5".
    Pages(String),
    Edit(Edit),
}

pub fn ending_of(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn kind_of(path: &str) -> Option<Kind> {
    let e = ending_of(path);
    let e = e.as_str();
    let kinds: [(&[&str], Kind); 7] = [
        (&picture::ENDINGS, Kind::Picture),
        (&SOUND, Kind::Sound),
        (&VIDEO, Kind::Video),
        (&DOCUMENT, Kind::Document),
        (&["pdf"], Kind::Pdf),
        (&SHEET, Kind::Sheet),
        (&SLIDES, Kind::Slides),
    ];
    kinds.into_iter().find(|(all, _)| all.contains(&e)).map(|(_, k)| k)
}

/// The files of the first one's kind: what is converted together.
pub fn together(files: &[String]) -> Option<(Kind, Vec<String>)> {
    let kind = files.iter().find_map(|f| kind_of(f))?;
    Some((kind, files.iter().filter(|f| kind_of(f) == Some(kind)).cloned().collect()))
}

/// What to offer for `files`, with what is on this PC: not the format they
/// already have.
pub fn offers(kind: Kind, files: &[String], engine: Option<Engine>) -> Vec<To> {
    let all: &[To] = match kind {
        Kind::Picture => &[To::Png, To::Jpg, To::Pdf, To::Tiff, To::Bmp],
        Kind::Sound => &[To::Mp3, To::M4a, To::Wav, To::Flac],
        Kind::Video => &[To::Mp4, To::Mp4Small, To::Mp3, To::Wav],
        // LibreOffice takes a PDF's text for drawings.
        Kind::Pdf if engine == Some(Engine::Libre) => &[To::Docx, To::Jpg, To::Png],
        Kind::Pdf if engine.is_some() => &[To::Docx, To::Txt, To::Jpg, To::Png],
        Kind::Pdf => &[To::Jpg, To::Png],
        Kind::Any => &[],
        _ if engine.is_none() => &[],
        Kind::Document => &[To::Pdf, To::Docx, To::Txt, To::Rtf, To::Jpg, To::Png],
        Kind::Sheet => &[To::Pdf, To::Xlsx, To::Csv],
        Kind::Slides => &[To::Pdf, To::Pptx, To::Jpg, To::Png],
    };
    let same = |to: To, file: &str| match ending_of(file).as_str() {
        "jpeg" | "jfif" => to == To::Jpg,
        "tif" => to == To::Tiff,
        e => to != To::Mp4Small && e == to.ending(),
    };
    all.iter().copied().filter(|to| !files.iter().all(|f| same(*to, f))).collect()
}

/// What the drag ring's tools offer for `files`, and the files each takes.
pub fn tools(files: &[String]) -> Vec<(To, Kind, Vec<String>)> {
    let pictures: Vec<String> = match together(files) {
        Some((Kind::Picture, all)) => all.into_iter().filter(|f| ending_of(f) != "gif").collect(),
        _ => Vec::new(),
    };
    let mut out = Vec::new();
    if !pictures.is_empty() {
        out.extend([To::Half, To::Smaller, To::Gray, To::Clean, To::Edit].map(|to| (to, Kind::Picture, pictures.clone())));
    }
    if let Some((Kind::Video, films)) = together(files) {
        out.push((To::Gif, Kind::Video, films));
    }
    if let Some((Kind::Pdf, all)) = together(files) {
        out.push((if all.len() > 1 { To::Merge } else { To::Pages }, Kind::Pdf, all.clone()));
        out.push((To::Split, Kind::Pdf, all));
    }
    // An archive on its own is squeezed already.
    let zipped = matches!(files, [one] if ["zip", "7z", "rar"].contains(&ending_of(one).as_str()) && !Path::new(one).is_dir());
    // A whole drive has no name to give it, nor a place beside it.
    let drive = files.iter().any(|f| Path::new(f).file_name().is_none());
    if !files.is_empty() && !zipped && !drive {
        out.push((To::Zip, Kind::Any, files.to_vec()));
    }
    out
}

/// A name in `dir` nothing has yet: "a.png", "a (2).png", …
pub fn free_name(dir: &Path, stem: &str, ending: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(format!("{stem}.{ending}"));
    if !taken(&first) {
        return first;
    }
    (2..).map(|n| dir.join(format!("{stem} ({n}).{ending}"))).find(|p| !taken(p)).unwrap_or(first)
}

/// Goes on with the next free name while others take them in between.
fn until_free<T>(dir: &Path, stem: &str, ending: &str, make: impl Fn(&Path) -> io::Result<T>) -> io::Result<(PathBuf, T)> {
    const TRIES: usize = 50;
    let mut last = io::Error::from(ErrorKind::AlreadyExists);
    for _ in 0..TRIES {
        let path = free_name(dir, stem, ending, Path::exists);
        match make(&path) {
            Ok(t) => return Ok((path, t)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Writes `bytes` to a file that wasn't there before.
pub fn write_new(dir: &Path, stem: &str, ending: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let (path, mut file) = until_free(dir, stem, ending, |p| OpenOptions::new().write(true).create_new(true).open(p))?;
    file.write_all(bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(&path);
    })?;
    Ok(path)
}

/// A file being made, under a name that says so; it goes away unless it is
/// finished.
struct Unfinished(PathBuf);

impl Unfinished {
    fn begin(dir: &Path, name: &str) -> io::Result<Unfinished> {
        write_new(dir, name, "part", &[]).map(Unfinished)
    }

    /// Gives it its name; a file that has it already stays as it is.
    fn finish(self, dir: &Path, stem: &str, ending: &str) -> io::Result<PathBuf> {
        let from = HSTRING::from(self.0.as_path());
        let moved = |to: &Path| unsafe { MoveFileExW(&from, &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }.map_err(io::Error::from);
        until_free(dir, stem, ending, moved).map(|(path, _)| path)
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        // Finished, it is no longer under this name.
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Says `what`, and notes why.
/// Logs why, in English; gives `what` (a key) in the current language.
pub fn cannot(what: &str, e: impl std::fmt::Display) -> String {
    log::debug(&format!("convert: {what}: {e}"));
    crate::i18n::tr(what).to_string()
}

const UNREADABLE: &str = k!("Windows can't read that picture");
const UNWRITTEN: &str = k!("That picture couldn't be written");

fn factory() -> Result<windows::Win32::Graphics::Imaging::IWICImagingFactory, String> {
    picture::factory().map_err(|e| cannot(k!("Windows' picture support is missing"), e))
}

/// The picture upright, at full size.
fn read(wic: &windows::Win32::Graphics::Imaging::IWICImagingFactory, file: &str) -> Result<(u32, u32, Vec<u8>), String> {
    picture::open(wic, Path::new(file)).and_then(|p| picture::pixels(wic, &p, u32::MAX)).map_err(|e| cannot(UNREADABLE, e))
}

/// A picture file's new bytes.
fn picture_bytes(files: &[String], to: To, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<Vec<u8>, String> {
    let wic = factory()?;
    let format = match to {
        To::Jpg | To::Pdf => picture::Format::Jpeg,
        To::Bmp => picture::Format::Bmp,
        To::Tiff => picture::Format::Tiff,
        _ => picture::Format::Png,
    };
    let encode = |file: &String| -> Result<Page, String> {
        let (w, h, px) = read(&wic, file)?;
        let jpeg = picture::encode(&wic, w, h, &px, format, picture::JPEG_QUALITY).map_err(|e| cannot(UNWRITTEN, e))?;
        Ok(Page { jpeg, size: (w, h) })
    };
    if to != To::Pdf {
        return files.first().ok_or_else(|| crate::i18n::tr(UNREADABLE).to_string()).and_then(encode).map(|p| p.jpeg);
    }
    let mut pages = Vec::new();
    for (i, f) in files.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        // Which one it is matters among many.
        let named = |why: String| format!("{why}: {}", Path::new(f).file_name().unwrap_or_default().to_string_lossy());
        pages.push(encode(f).map_err(|e| if files.len() > 1 { named(e) } else { e })?);
        progress((i + 1) as f32 / files.len() as f32);
    }
    Ok(pdf::write(&pages))
}

/// The format a changed picture is written in: its own where Windows can write
/// it, else one that loses nothing see-through.
pub fn kept_format(file: &str, solid: bool) -> picture::Format {
    match ending_of(file).as_str() {
        "jpg" | "jpeg" | "jfif" => picture::Format::Jpeg,
        "png" => picture::Format::Png,
        "bmp" => picture::Format::Bmp,
        "tif" | "tiff" => picture::Format::Tiff,
        _ if solid => picture::Format::Jpeg,
        _ => picture::Format::Png,
    }
}

/// What a picture tool makes of `file`: the new bytes and their ending.
fn changed_picture(file: &str, to: To, how: &How) -> Result<(Vec<u8>, &'static str), String> {
    let wic = factory()?;
    // Only the first would be left of a scan's pages or a moving picture. An
    // icon's are the same picture in other sizes.
    if ["tif", "tiff", "webp"].contains(&ending_of(file).as_str()) && picture::count(&wic, Path::new(file)) > 1 {
        return Err(crate::i18n::tr("That file holds several pictures").into());
    }
    let read = || -> windows::core::Result<(u32, u32, Vec<u8>)> {
        let p = picture::open(&wic, Path::new(file))?;
        let (w, h) = picture::size(&p)?;
        if let How::Edit(edit) = how {
            let (at, size) = cut(edit.crop, (w, h));
            let (w, h) = edit.scaled(size);
            let p = if size == (w, h) && at == (0, 0) { p } else { picture::part(&wic, &p, at, size)? };
            return Ok((w, h, picture::scaled(&wic, &p, w, h)?));
        }
        if to != To::Half {
            return picture::pixels(&wic, &p, u32::MAX);
        }
        let (w, h) = ((w / 2).max(1), (h / 2).max(1));
        Ok((w, h, picture::scaled(&wic, &p, w, h)?))
    };
    let (w, h, mut px) = read().map_err(|e| cannot(UNREADABLE, e))?;
    if to == To::Gray {
        // Weighed as the eye sees them. Alpha stays, and premultiplied
        // colours may be weighed as they are.
        for p in px.chunks_exact_mut(4) {
            let grey = (114 * u32::from(p[0]) + 587 * u32::from(p[1]) + 299 * u32::from(p[2]) + 500) / 1000;
            p[..3].fill(grey as u8);
        }
    }
    let format = if to == To::Smaller { picture::Format::Jpeg } else { kept_format(file, px.chunks_exact(4).all(|p| p[3] == 0xFF)) };
    let quality = match to {
        To::Edit if let How::Edit(edit) = how => f32::from(edit.quality) / 100.0,
        To::Smaller => 0.70,
        // Only the details are to go, so as little else as can be.
        To::Clean => 0.95,
        _ => picture::JPEG_QUALITY,
    };
    // A wide-gamut photo keeps its colours. Not in black and white: the grey was
    // weighed as plain screens show colours, not by the source's profile.
    let profile = if to == To::Gray { None } else { picture::profile(&wic, Path::new(file)) };
    let bytes = picture::encode_with(&wic, w, h, &px, format, quality, profile.as_ref()).map_err(|e| cannot(UNWRITTEN, e))?;
    if to == To::Smaller {
        let before = std::fs::metadata(file).map_err(|e| cannot(UNREADABLE, e))?.len();
        if bytes.len() as u64 >= before {
            return Err(crate::i18n::tr("That picture can't be made smaller").into());
        }
    }
    let ending = match format {
        picture::Format::Jpeg => "jpg",
        picture::Format::Png => "png",
        picture::Format::Bmp => "bmp",
        picture::Format::Tiff => "tiff",
    };
    Ok((bytes, ending))
}

/// Says what became of a PDF.
fn pdf_trouble(t: Trouble) -> String {
    match t {
        Trouble::Stopped => String::new(),
        Trouble::Locked => crate::i18n::tr("That PDF is protected against changes").into(),
        Trouble::Broken => crate::i18n::tr(pages::UNREADABLE).into(),
        Trouble::Write(e) => cannot(NO_ROOM, e),
    }
}

/// The PDF `file`, if it is all there: as many pages as Windows sees in it.
fn open_pdf(file: &Path) -> Result<Doc, String> {
    // First, as it knows a password from a broken file.
    let count = pages::count(file)?;
    let doc = std::fs::read(file).map_err(Trouble::Write).and_then(Doc::open);
    let doc = doc.map_err(|t| if let Trouble::Write(e) = t { cannot(pages::UNREADABLE, e) } else { pdf_trouble(t) })?;
    if doc.count() == count { Ok(doc) } else { Err(cannot(pages::UNREADABLE, format!("{} pages, Windows sees {count}", doc.count()))) }
}

/// Writes a new PDF to `out`, and has Windows look whether it is a good one.
fn new_pdf(out: &Path, pages: usize, fill: impl FnOnce(&mut pdfdoc::Writer<io::BufWriter<std::fs::File>>) -> Result<(), String>) -> Result<(), String> {
    let file = std::fs::File::create(out).map_err(|e| cannot(NO_ROOM, e))?;
    let mut w = pdfdoc::Writer::new(io::BufWriter::new(file)).map_err(pdf_trouble)?;
    fill(&mut w)?;
    w.finish().and_then(|mut f| f.flush().map_err(Trouble::Write)).map_err(pdf_trouble)?;
    match pages::count(out) {
        Ok(n) if n == pages => Ok(()),
        seen => Err(cannot(k!("That PDF can't be taken apart"), format!("{pages} pages became {seen:?}"))),
    }
}

/// All pages of `files` in one new PDF beside the first, in the order of the
/// files' names: that of a drag says nothing.
fn merge(files: &[String], dir: &Path, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<String, String> {
    let mut files = files.to_vec();
    files.sort_by(|a, b| unsafe { StrCmpLogicalW(&HSTRING::from(a.as_str()), &HSTRING::from(b.as_str())) }.cmp(&0));
    let name = zip_name(&files);
    let part = Unfinished::begin(dir, &format!("{name}.pdf")).map_err(|e| cannot(NO_ROOM, e))?;
    // Which one it is matters among many, and a page must not lack silently.
    let named = |why: String, f: &str| if why.is_empty() { why } else { format!("{why}: {}", Path::new(f).file_name().unwrap_or_default().to_string_lossy()) };
    let mut counts = Vec::new();
    for f in &files {
        counts.push(pages::count(Path::new(f)).map_err(|e| named(e, f))?);
    }
    new_pdf(&part.0, counts.iter().sum(), |w| {
        for (i, f) in files.iter().enumerate() {
            let doc = open_pdf(Path::new(f)).map_err(|e| named(e, f))?;
            let all: Vec<usize> = (0..doc.count()).collect();
            w.add(&doc, &all, stop, &|p| progress((i as f32 + p) / files.len() as f32)).map_err(pdf_trouble)?;
        }
        Ok(())
    })?;
    let done = part.finish(dir, &name, "pdf").map_err(|e| cannot(NO_ROOM, e))?;
    Ok(done.to_string_lossy().into_owned())
}

/// A PDF of each page of `file`, in the folder `out`.
fn split(file: &Path, out: &Path, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<Vec<Made>, String> {
    let doc = open_pdf(file)?;
    if doc.count() == 1 {
        return Err(crate::i18n::tr("That PDF has only one page").into());
    }
    (0..doc.count())
        .map(|i| {
            let path = out.join(format!("page{i}.pdf"));
            new_pdf(&path, 1, |w| w.add(&doc, &[i], stop, &|_| {}).map_err(pdf_trouble))?;
            progress((i + 1) as f32 / doc.count() as f32);
            Ok((path, String::new()))
        })
        .collect()
}

/// What the ZIP of `items` is called: after the one thing in it, or after the
/// folder they were in.
fn zip_name(items: &[String]) -> String {
    let first = Path::new(&items[0]);
    let own = match items {
        // A folder's dots don't start an ending.
        [_] if first.is_dir() => first.file_name(),
        [_] => first.file_stem(),
        _ => first.parent().and_then(Path::file_name),
    };
    own.map_or_else(|| crate::i18n::tr("Files").into(), |n| n.to_string_lossy().into_owned())
}

/// All of `items` in one new ZIP beside the first.
fn zip_up(items: &[String], dir: &Path, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<String, String> {
    let name = zip_name(items);
    let part = Unfinished::begin(dir, &format!("{name}.zip")).map_err(|e| cannot(NO_ROOM, e))?;
    let paths: Vec<PathBuf> = items.iter().map(PathBuf::from).collect();
    zip::write(&paths, &part.0, stop, progress).map_err(|trouble| match trouble {
        zip::Trouble::Stopped => String::new(),
        zip::Trouble::Read(path, e) => {
            log::debug(&format!("zip: {e}"));
            crate::i18n::trf("This file can't be read: {}", &[&path.file_name().unwrap_or_default().to_string_lossy()])
        }
        zip::Trouble::Write(e) => cannot(NO_ROOM, e),
    })?;
    let done = part.finish(dir, &name, "zip").map_err(|e| cannot(NO_ROOM, e))?;
    Ok(done.to_string_lossy().into_owned())
}

const NO_ROOM: &str = k!("That folder can't be written to");

/// A name Windows takes: sheets may be called things files may not.
fn cleaned(name: &str) -> String {
    let ok = |c: char| !c.is_control() && !"<>:\"/\\|?*".contains(c);
    let name: String = name.chars().map(|c| if ok(c) { c } else { '_' }).collect();
    name.trim().trim_end_matches('.').to_string()
}

/// A folder called `name` that wasn't there before.
fn new_folder(dir: &Path, name: &str) -> io::Result<PathBuf> {
    free_folder(dir, name, |p| std::fs::create_dir(p))
}

/// Does `make` with the first free name for a folder: "a", "a (2)", …
fn free_folder(dir: &Path, name: &str, make: impl Fn(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
    let names = std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name} ({n})")));
    for path in names.map(|n| dir.join(n)).take(1000) {
        match make(&path) {
            // (Moving onto a folder is "access denied".)
            Err(_) if path.exists() => {}
            done => return done.map(|()| path),
        }
    }
    Err(io::Error::from(ErrorKind::AlreadyExists))
}

/// Puts what was made next to the original: one file, or a folder of them
/// ("report 01.png", "prices - May.csv").
fn place(made: &[Made], dir: &Path, stem: &str, ending: &str, stop: &AtomicBool) -> io::Result<PathBuf> {
    if let [(one, _)] = made {
        let part = Unfinished::begin(dir, &format!("{stem}.{ending}"))?;
        std::fs::copy(one, &part.0)?;
        return part.finish(dir, stem, ending);
    }
    // Under a name that says it isn't finished, until it is.
    let folder = new_folder(dir, &format!("{stem}.part"))?;
    let digits = made.len().to_string().len();
    let fill = || {
        for (i, (file, name)) in made.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return Err(io::Error::from(ErrorKind::Interrupted));
            }
            let own = if name.is_empty() { format!("{stem} {:0digits$}", i + 1) } else { format!("{stem} - {}", cleaned(name)) };
            std::fs::copy(file, free_name(&folder, &own, ending, Path::exists))?;
        }
        let from = HSTRING::from(folder.as_path());
        free_folder(dir, stem, |to| unsafe { MoveFileExW(&from, &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }.map_err(io::Error::from))
    };
    fill().inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&folder);
    })
}

/// One new file from `files` (several pictures become one PDF, and all that
/// there is one ZIP).
fn make(files: &[String], kind: Kind, to: To, how: &How, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<String, String> {
    let first = Path::new(&files[0]);
    let (dir, stem) = first.parent().zip(first.file_stem()).ok_or(crate::i18n::tr("That file has no name"))?;
    let stem = stem.to_string_lossy();
    if to == To::Zip {
        return zip_up(files, dir, stop, progress);
    }
    if to == To::Merge {
        return merge(files, dir, stop, progress);
    }
    if matches!(to, To::Half | To::Smaller | To::Gray | To::Clean | To::Edit) {
        // Made first: only then is it known what it ends in.
        let (bytes, ending) = changed_picture(&files[0], to, how)?;
        if stop.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        let part = Unfinished::begin(dir, &format!("{stem}.{ending}")).map_err(|e| cannot(NO_ROOM, e))?;
        std::fs::write(&part.0, bytes).map_err(|e| cannot(NO_ROOM, e))?;
        let done = part.finish(dir, &stem, ending).map_err(|e| cannot(NO_ROOM, e))?;
        return Ok(done.to_string_lossy().into_owned());
    }
    if let (To::Pages, How::Pages(text)) = (to, how) {
        let doc = open_pdf(first)?;
        let chosen = pdfdoc::chosen(text, doc.count()).ok_or(crate::i18n::tr("That file doesn't have those pages"))?;
        let part = Unfinished::begin(dir, &format!("{stem}.pdf")).map_err(|e| cannot(NO_ROOM, e))?;
        new_pdf(&part.0, chosen.len(), |w| w.add(&doc, &chosen, stop, &progress).map_err(pdf_trouble))?;
        let done = part.finish(dir, &stem, "pdf").map_err(|e| cannot(NO_ROOM, e))?;
        return Ok(done.to_string_lossy().into_owned());
    }
    if kind.is_document() {
        let work = WorkDir::new().map_err(|e| cannot(k!("There is no room to work in"), e))?;
        let made = match to {
            To::Split => split(first, &work.at("out"), stop, progress)?,
            _ => documents::make(first, kind, to, &work, stop, progress)?,
        };
        if stop.load(Ordering::Relaxed) || made.is_empty() {
            return Err(if made.is_empty() { crate::i18n::tr("Nothing came out of that file").into() } else { String::new() });
        }
        let placed = place(&made, dir, &stem, to.ending(), stop).map(|p| p.to_string_lossy().into_owned());
        return placed.map_err(|e| if e.kind() == ErrorKind::Interrupted { String::new() } else { cannot(NO_ROOM, e) });
    }
    let part = Unfinished::begin(dir, &format!("{stem}.{}", to.ending())).map_err(|e| cannot(NO_ROOM, e))?;
    match kind {
        Kind::Picture => std::fs::write(&part.0, picture_bytes(files, to, stop, progress)?).map_err(|e| cannot(NO_ROOM, e))?,
        _ if to == To::Gif => gif::make(first, &part.0, stop, progress)?,
        _ => media::convert(first, &part.0, to, stop, progress)?,
    }
    let done = part.finish(dir, &stem, to.ending()).map_err(|e| cannot(NO_ROOM, e))?;
    Ok(done.to_string_lossy().into_owned())
}

/// How a job went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub made: Vec<String>,
    /// The files that couldn't be converted, and why the first one couldn't.
    pub failed: Vec<String>,
    pub why: String,
    pub stopped: bool,
}

/// Converts `files` one after another (pictures into one PDF together, and all
/// into one ZIP). One that can't be converted doesn't keep the others from it.
pub fn convert(files: &[String], kind: Kind, to: To, how: &How, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Outcome {
    let one = matches!(to, To::Zip | To::Merge) || to == To::Pdf && kind == Kind::Picture;
    let jobs: Vec<&[String]> = if one { vec![files] } else { files.chunks(1).collect() };
    let mut out = Outcome::default();
    for (i, job) in jobs.iter().enumerate() {
        let part = |p: f32| progress((i as f32 + p) / jobs.len() as f32);
        let done = if stop.load(Ordering::Relaxed) { Err(String::new()) } else { make(job, kind, to, how, stop, &part) };
        match done {
            Ok(file) => out.made.push(file),
            // Stopped.
            Err(why) if why.is_empty() => {
                out.stopped = true;
                break;
            }
            Err(why) => {
                if out.failed.is_empty() {
                    out.why = why;
                }
                out.failed.push(job[0].clone());
            }
        }
        part(1.0);
    }
    out
}

/// The job going on, to stop it when the app ends.
static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

fn running() -> std::sync::MutexGuard<'static, Option<Arc<AtomicBool>>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Stops what is running and waits (not for long) until its unfinished file
/// is gone.
pub fn end() {
    const WAIT: Duration = Duration::from_secs(3);
    let since = Instant::now();
    if let Some(stop) = running().as_ref() {
        stop.store(true, Ordering::Relaxed);
    }
    while running().is_some() && since.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs a job in the background, telling `tx` how it goes. The flag stops it.
pub fn start(job: u64, files: Vec<String>, kind: Kind, to: To, how: How, tx: EventSender) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    *running() = Some(stop.clone());
    net::spawn("convert", move || {
        let tell = std::sync::Mutex::new((tx.clone(), 0.0f32));
        let progress = |part: f32| {
            // A hundred steps are plenty.
            if let Ok(mut t) = tell.lock() {
                if part - t.1 >= 0.01 {
                    t.1 = part;
                    t.0.send(AppEvent::Tool(News::Progress { job, part }));
                }
            }
        };
        let outcome = convert(&files, kind, to, &how, &flag, &progress);
        *running() = None;
        tx.send(AppEvent::Tool(News::Converted { job, outcome }));
    });
    stop
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    /// A PDF of `n` pages, each a picture of its own shape.
    fn pdf_of(shapes: &[(u32, u32)]) -> Vec<u8> {
        let wic = picture::factory().unwrap();
        let page = |&(w, h): &(u32, u32)| Page { jpeg: picture::encode(&wic, w, h, &vec![200; (w * h * 4) as usize], picture::Format::Jpeg, 0.9).unwrap(), size: (w, h) };
        pdf::write(&shapes.iter().map(page).collect::<Vec<_>>())
    }

    /// Whether each page of the PDF `file` is wider than high.
    fn wide(file: &str) -> Vec<bool> {
        pages::sizes(Path::new(file)).iter().map(|(w, h)| w > h).collect()
    }

    #[test]
    fn pdfs_become_one_in_the_order_of_their_names() {
        let t = Temp::new("merge");
        // As a drag may give them: the one that was grabbed first.
        let files = [t.file("Bills\\part 10.pdf", &pdf_of(&[(20, 40)])), t.file("Bills\\part 2.pdf", &pdf_of(&[(40, 20), (40, 20)]))];
        let made = only(&files, Kind::Pdf, To::Merge);
        assert!(made.ends_with("\\Bills.pdf"), "{made}");
        assert_eq!(wide(&made), [true, true, false]);
        // One that can't be read: none at all, and it is named.
        let bad = [files.to_vec(), vec![t.file("Bills\\x.pdf", b"no")]].concat();
        let o = convert(&bad, Kind::Pdf, To::Merge, &How::Usual, &AtomicBool::new(false), &|_| {});
        assert!(o.made.is_empty() && o.why.ends_with("x.pdf"), "{}", o.why);
        assert_eq!(std::fs::read_dir(t.0.join("Bills")).unwrap().count(), 4);
    }

    #[test]
    fn a_pdf_is_split_into_its_pages() {
        let t = Temp::new("split");
        let file = t.file("a.pdf", &pdf_of(&[(20, 40), (40, 20)]));
        let made = only(&[file.clone()], Kind::Pdf, To::Split);
        assert_eq!((wide(&format!("{made}\\a 1.pdf")), wide(&format!("{made}\\a 2.pdf"))), (vec![false], vec![true]));
        let o = convert(&[t.file("one.pdf", &pdf_of(&[(9, 9)]))], Kind::Pdf, To::Split, &How::Usual, &AtomicBool::new(false), &|_| {});
        assert_eq!(o.why, "That PDF has only one page");
        assert_eq!(t.names(), ["a", "a.pdf", "one.pdf"]);
    }

    #[test]
    fn chosen_pages_come_in_the_order_asked_for() {
        let t = Temp::new("pages");
        let file = [t.file("a.pdf", &pdf_of(&[(20, 40), (40, 20), (20, 40)]))];
        let run = |pages: &str| convert(&file, Kind::Pdf, To::Pages, &How::Pages(pages.into()), &AtomicBool::new(false), &|_| {});
        let o = run("2, 1");
        assert!(o.made[0].ends_with("\\a (2).pdf"), "{o:?}");
        assert_eq!(wide(&o.made[0]), [true, false]);
        assert!(run("4").made.is_empty());
        assert_eq!(t.names(), ["a (2).pdf", "a.pdf"]);
    }

    #[test]
    fn a_picture_is_cut_then_made_smaller() {
        let t = Temp::new("crop");
        // Blue, and the right half red.
        let px: Vec<u8> = (0..40 * 20).flat_map(|i| if i % 40 < 20 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect();
        let file = [t.picture("a.png", (40, 20), &px, picture::Format::Png, 1.0)];
        let edit = Edit { crop: super::super::crop::Frame { l: 5000, t: 0, r: 10_000, b: 5000 }, size: 50, quality: 85 };
        let o = convert(&file, Kind::Picture, To::Edit, &How::Edit(edit), &AtomicBool::new(false), &|_| {});
        assert!(o.made[0].ends_with("a (2).png"), "{o:?}");
        let (w, h, px) = pixels_of(&o.made[0]);
        assert_eq!((w, h), (10, 5));
        assert!(px.chunks_exact(4).all(|p| p == [0, 0, 255, 255]));
    }

    /// PDFs other programs made, from the folder NP_PDFS; what is made goes to
    /// `made` in it, for other programs to look at.
    #[test]
    #[ignore = "reads the PDFs in NP_PDFS"]
    fn pdfs_of_other_programs() {
        let dir = PathBuf::from(std::env::var("NP_PDFS").unwrap());
        let _ = Temp::new("com");
        let mut files: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path().to_string_lossy().into_owned()).filter(|f| f.ends_with(".pdf")).collect();
        files.sort();
        for f in &files {
            let run = |to, how: &How| convert(std::slice::from_ref(f), Kind::Pdf, to, how, &AtomicBool::new(false), &|_| {});
            let n = pages::count(Path::new(f));
            let since = Instant::now();
            let all = run(To::Pages, &How::Pages("1-".into()));
            println!("{} {n:?}: {:?} {} ms, split {:?}", ending_name(f), all, since.elapsed().as_millis(), run(To::Split, &How::Usual));
        }
        println!("{:?}", convert(&files, Kind::Pdf, To::Merge, &How::Usual, &AtomicBool::new(false), &|_| {}));
    }

    fn ending_name(f: &str) -> String {
        Path::new(f).file_name().unwrap().to_string_lossy().into_owned()
    }

    /// A folder of the test's own, gone when the test ends.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            let dir = std::env::temp_dir().join(format!("np-tool-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }

        fn file(&self, name: &str, bytes: &[u8]) -> String {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            path.to_string_lossy().into_owned()
        }

        fn picture(&self, name: &str, (w, h): (u32, u32), px: &[u8], format: picture::Format, quality: f32) -> String {
            let wic = picture::factory().unwrap();
            self.file(name, &picture::encode(&wic, w, h, px, format, quality).unwrap())
        }

        /// Every name in it, sorted.
        fn names(&self) -> Vec<String> {
            let mut all: Vec<String> = std::fs::read_dir(&self.0).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
            all.sort();
            all
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Opaque pixels no format squeezes much.
    fn noise(w: u32, h: u32) -> Vec<u8> {
        let mut x = 0x2545_F491u32;
        (0..w * h)
            .flat_map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                let [a, b, c, _] = x.to_le_bytes();
                [a, b, c, 255]
            })
            .collect()
    }

    /// The one file a job made.
    fn only(files: &[String], kind: Kind, to: To) -> String {
        let o = convert(files, kind, to, &How::Usual, &AtomicBool::new(false), &|_| {});
        assert_eq!((o.made.len(), o.why.as_str()), (1, ""));
        o.made[0].clone()
    }

    fn pixels_of(file: &str) -> (u32, u32, Vec<u8>) {
        read(&picture::factory().unwrap(), file).unwrap()
    }

    #[test]
    fn tools_take_what_they_can_use() {
        let of = |files: &[&str]| tools(&s(files)).into_iter().map(|(to, _, files)| (to, files)).collect::<Vec<_>>();
        let pictures = s(&["b.png", "c.jpg"]);
        let mut want: Vec<(To, Vec<String>)> = [To::Half, To::Smaller, To::Gray, To::Clean, To::Edit].map(|to| (to, pictures.clone())).to_vec();
        want.push((To::Zip, s(&["a.exe", "b.png", "c.jpg"])));
        assert_eq!(of(&["a.exe", "b.png", "c.jpg"]), want);
        assert_eq!(of(&["a.gif"]), [(To::Zip, s(&["a.gif"]))]);
        assert_eq!(of(&["b.mp4", "a.png", "c.mov"]), [(To::Gif, s(&["b.mp4", "c.mov"])), (To::Zip, s(&["b.mp4", "a.png", "c.mov"]))]);
        assert_eq!(tools(&s(&["a.mp4"]))[0].1, Kind::Video);
        for zipped in ["a.zip", "a.7z", "a.RAR"] {
            assert_eq!(of(&[zipped]), [], "{zipped}");
        }
        assert_eq!(of(&["a.zip", "b.zip"]), [(To::Zip, s(&["a.zip", "b.zip"]))]);
        assert_eq!(of(&["folder"]), [(To::Zip, s(&["folder"]))]);
        assert_eq!(of(&[]), []);
        // It has no name a ZIP could take.
        assert_eq!(of(&[r"D:\"]), []);
        let kinds: Vec<Kind> = tools(&s(&["a.png"])).into_iter().map(|t| t.1).collect();
        assert_eq!(kinds, [[Kind::Picture; 5].as_slice(), &[Kind::Any]].concat());
    }

    #[test]
    fn a_picture_keeps_its_format_where_it_can() {
        use picture::Format::*;
        for (file, format) in [("a.JPG", Jpeg), ("a.jfif", Jpeg), ("a.png", Png), ("a.bmp", Bmp), ("a.tif", Tiff), ("a.tiff", Tiff)] {
            assert_eq!(kept_format(file, true), format, "{file}");
            assert_eq!(kept_format(file, false), format, "{file}");
        }
        assert_eq!((kept_format("a.webp", true), kept_format("a.webp", false)), (Jpeg, Png));
    }

    #[test]
    fn half_is_half_and_keeps_the_format() {
        let t = Temp::new("half");
        let a = t.picture("a.png", (5, 3), &noise(5, 3), picture::Format::Png, picture::JPEG_QUALITY);
        let b = t.picture("b.png", (1, 1), &noise(1, 1), picture::Format::Png, picture::JPEG_QUALITY);
        let small = only(&[a], Kind::Picture, To::Half);
        assert!(small.ends_with("a (2).png"), "{small}");
        let (w, h, _) = pixels_of(&small);
        assert_eq!((w, h), (2, 1));
        let (w, h, _) = pixels_of(&only(&[b], Kind::Picture, To::Half));
        assert_eq!((w, h), (1, 1));
    }

    #[test]
    fn grey_has_no_colour_and_keeps_what_is_see_through() {
        let t = Temp::new("grey");
        // Solid red beside half see-through blue.
        let a = t.picture("a.png", (2, 1), &[0, 0, 255, 255, 128, 0, 0, 128], picture::Format::Png, picture::JPEG_QUALITY);
        let (_, _, px) = pixels_of(&only(&[a], Kind::Picture, To::Gray));
        assert!(px.chunks_exact(4).all(|p| p[0] == p[1] && p[1] == p[2]), "{px:?}");
        assert!(px[0].abs_diff(76) <= 1 && px[4].abs_diff(15) <= 1, "{px:?}");
        assert_eq!((px[3], px[7]), (255, 128));
    }

    /// A JPG lying on its side, with a note of it and of where it was taken.
    fn phone_photo(path: &str) {
        use windows::Win32::Foundation::GENERIC_WRITE;
        use windows::Win32::Graphics::Imaging::{GUID_ContainerFormatJpeg, GUID_WICPixelFormat32bppBGRA, WICBitmapEncoderNoCache};
        use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
        use windows::core::w;
        let wic = picture::factory().unwrap();
        unsafe {
            let stream = wic.CreateStream().unwrap();
            stream.InitializeFromFilename(&HSTRING::from(path), GENERIC_WRITE.0).unwrap();
            let encoder = wic.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null()).unwrap();
            encoder.Initialize(&stream, WICBitmapEncoderNoCache).unwrap();
            let (mut page, mut options) = (None, None);
            encoder.CreateNewFrame(&mut page, &mut options).unwrap();
            let page = page.unwrap();
            page.Initialize(options.as_ref()).unwrap();
            page.SetSize(4, 2).unwrap();
            let meta = page.GetMetadataQueryWriter().unwrap();
            meta.SetMetadataByName(w!("/app1/ifd/{ushort=274}"), &PROPVARIANT::from(6u16)).unwrap();
            // GPS: below sea level.
            meta.SetMetadataByName(w!("/app1/ifd/gps/{ushort=5}"), &PROPVARIANT::from(1u8)).unwrap();
            let bitmap = wic.CreateBitmapFromMemory(4, 2, &GUID_WICPixelFormat32bppBGRA, 16, &noise(4, 2)).unwrap();
            page.WriteSource(&bitmap, std::ptr::null()).unwrap();
            page.Commit().unwrap();
            encoder.Commit().unwrap();
        }
    }

    /// Whether the file's metadata answers `query`.
    fn says(file: &str, query: windows::core::PCWSTR) -> bool {
        use windows::Win32::Foundation::GENERIC_READ;
        use windows::Win32::Graphics::Imaging::WICDecodeMetadataCacheOnDemand;
        use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
        let wic = picture::factory().unwrap();
        unsafe {
            let decoder = wic.CreateDecoderFromFilename(&HSTRING::from(file), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap();
            let meta = decoder.GetFrame(0).unwrap().GetMetadataQueryReader().unwrap();
            meta.GetMetadataByName(query, &mut PROPVARIANT::default()).is_ok()
        }
    }

    #[test]
    fn no_details_are_left() {
        use windows::core::w;
        let t = Temp::new("details");
        let a = t.0.join("a.jpg").to_string_lossy().into_owned();
        phone_photo(&a);
        assert!(says(&a, w!("/app1/ifd/gps/{ushort=5}")) && says(&a, w!("System.Photo.Orientation")));
        let clean = only(&[a], Kind::Picture, To::Clean);
        assert!(!says(&clean, w!("/app1")));
        let (w, h, _) = pixels_of(&clean);
        assert_eq!((w, h), (2, 4));
    }

    /// A colour profile as far as anyone here reads one: its header, saying
    /// what colours it is for, and no tables.
    fn profile(space: &[u8; 4]) -> Vec<u8> {
        let mut p = vec![0u8; 132];
        p[..4].copy_from_slice(&132u32.to_be_bytes());
        p[8] = 2;
        p[12..16].copy_from_slice(b"mntr");
        p[16..20].copy_from_slice(space);
        p[20..24].copy_from_slice(b"XYZ ");
        p[36..40].copy_from_slice(b"acsp");
        p
    }

    /// A picture that carries `profile`.
    fn coloured(t: &Temp, name: &str, format: picture::Format, profile: &[u8]) -> String {
        let wic = picture::factory().unwrap();
        let bytes = unsafe {
            let context = wic.CreateColorContext().unwrap();
            context.InitializeFromMemory(profile).unwrap();
            picture::encode_with(&wic, 64, 64, &noise(64, 64), format, 1.0, Some(&context)).unwrap()
        };
        t.file(name, &bytes)
    }

    /// The bytes of the colour profile in `file`, if it has one.
    fn profile_in(file: &str) -> Option<Vec<u8>> {
        use windows::Win32::Foundation::GENERIC_READ;
        use windows::Win32::Graphics::Imaging::{WICColorContextProfile, WICDecodeMetadataCacheOnDemand};
        let wic = picture::factory().unwrap();
        unsafe {
            let decoder = wic.CreateDecoderFromFilename(&HSTRING::from(file), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).unwrap();
            let mut all = [Some(wic.CreateColorContext().unwrap())];
            let mut count = 0;
            if decoder.GetFrame(0).unwrap().GetColorContexts(&mut all, &mut count).is_err() || count == 0 {
                return None;
            }
            let context = all[0].take().unwrap();
            if context.GetType().unwrap() != WICColorContextProfile {
                return None;
            }
            let mut len = 0;
            let _ = context.GetProfileBytes(&mut [], &mut len);
            let mut out = vec![0; len as usize];
            context.GetProfileBytes(&mut out, &mut len).unwrap();
            Some(out)
        }
    }

    #[test]
    fn a_picture_keeps_its_colour_profile() {
        use picture::Format::*;
        let t = Temp::new("colours");
        let rgb = profile(b"RGB ");
        for (name, format) in [("a.jpg", Jpeg), ("b.png", Png), ("c.tiff", Tiff)] {
            for to in [To::Half, To::Clean] {
                let from = coloured(&t, name, format, &rgb);
                assert_eq!(profile_in(&from).as_ref(), Some(&rgb), "{name}: the test's own file");
                assert_eq!(profile_in(&only(&[from], Kind::Picture, to)).as_ref(), Some(&rgb), "{name} {to:?}");
            }
        }
        let big = coloured(&t, "d.png", Png, &rgb);
        let small = only(&[big], Kind::Picture, To::Smaller);
        assert_eq!(profile_in(&small).as_ref(), Some(&rgb));
        // The profile is no detail of the photo.
        use windows::core::w;
        let clean = only(&[coloured(&t, "e.jpg", Jpeg, &rgb)], Kind::Picture, To::Clean);
        assert!(!says(&clean, w!("/app1")));
    }

    #[test]
    fn a_profile_that_would_be_wrong_for_the_pixels_stays_behind() {
        let t = Temp::new("colours-wrong");
        // Grey was weighed for plain screens, not for the source's profile.
        let a = coloured(&t, "a.jpg", picture::Format::Jpeg, &profile(b"RGB "));
        assert_eq!(profile_in(&only(&[a], Kind::Picture, To::Gray)), None);
        // What is written is RGB: a profile for ink or grey doesn't fit it.
        for (name, space) in [("b.jpg", b"CMYK"), ("c.jpg", b"GRAY")] {
            let from = coloured(&t, name, picture::Format::Jpeg, &profile(space));
            assert!(profile_in(&from).is_some(), "the test's own file");
            assert_eq!(profile_in(&only(&[from], Kind::Picture, To::Half)), None, "{name}");
        }
        // BMP takes no profile from us: the picture is made all the same.
        let bmp = coloured(&t, "d.bmp", picture::Format::Bmp, &profile(b"RGB "));
        only(&[bmp], Kind::Picture, To::Half);
    }

    #[test]
    fn a_smaller_file_is_smaller_or_not_made() {
        let t = Temp::new("smaller");
        let px = noise(128, 128);
        let big = t.picture("a.png", (128, 128), &px, picture::Format::Png, picture::JPEG_QUALITY);
        let small = only(std::slice::from_ref(&big), Kind::Picture, To::Smaller);
        assert!(small.ends_with("a.jpg"), "{small}");
        assert!(std::fs::metadata(&small).unwrap().len() < std::fs::metadata(&big).unwrap().len());
        let tiny = t.picture("b.jpg", (128, 128), &px, picture::Format::Jpeg, 0.3);
        let o = convert(&[tiny], Kind::Picture, To::Smaller, &How::Usual, &AtomicBool::new(false), &|_| {});
        assert!(o.made.is_empty());
        assert_eq!(o.why, "That picture can't be made smaller");
        assert_eq!(t.names(), ["a.jpg", "a.png", "b.jpg"]);
    }

    #[test]
    fn a_scan_of_several_pages_loses_none() {
        use windows::Win32::Foundation::GENERIC_WRITE;
        use windows::Win32::Graphics::Imaging::{GUID_ContainerFormatTiff, GUID_WICPixelFormat32bppBGRA, WICBitmapEncoderNoCache};
        let t = Temp::new("pages");
        let scan = t.0.join("scan.tif").to_string_lossy().into_owned();
        let wic = picture::factory().unwrap();
        unsafe {
            let stream = wic.CreateStream().unwrap();
            stream.InitializeFromFilename(&HSTRING::from(&scan), GENERIC_WRITE.0).unwrap();
            let encoder = wic.CreateEncoder(&GUID_ContainerFormatTiff, std::ptr::null()).unwrap();
            encoder.Initialize(&stream, WICBitmapEncoderNoCache).unwrap();
            for _ in 0..2 {
                let (mut page, mut options) = (None, None);
                encoder.CreateNewFrame(&mut page, &mut options).unwrap();
                let page = page.unwrap();
                page.Initialize(options.as_ref()).unwrap();
                page.SetSize(4, 2).unwrap();
                let bitmap = wic.CreateBitmapFromMemory(4, 2, &GUID_WICPixelFormat32bppBGRA, 16, &noise(4, 2)).unwrap();
                page.WriteSource(&bitmap, std::ptr::null()).unwrap();
                page.Commit().unwrap();
            }
            encoder.Commit().unwrap();
        }
        for to in [To::Half, To::Smaller, To::Gray, To::Clean] {
            let o = convert(std::slice::from_ref(&scan), Kind::Picture, to, &How::Usual, &AtomicBool::new(false), &|_| {});
            assert_eq!((o.made.len(), o.why.as_str()), (0, "That file holds several pictures"));
        }
        assert_eq!(t.names(), ["scan.tif"]);
    }

    #[test]
    fn a_zip_holds_all_that_was_dragged() {
        let t = Temp::new("zip-all");
        let files = vec![t.file("a.exe", b"a"), t.file("b.png", b"b"), t.0.join("folder").to_string_lossy().into_owned()];
        t.file("folder/c.txt", b"c");
        let zip = std::fs::read(only(&files, Kind::Any, To::Zip)).unwrap();
        for name in ["a.exe", "b.png", "folder/", "folder/c.txt"] {
            assert!(zip.windows(name.len()).any(|w| w == name.as_bytes()), "{name}");
        }
        // One ZIP for them all, with four entries.
        assert_eq!(zip[zip.len() - 12..zip.len() - 10], 4u16.to_le_bytes());
    }

    #[test]
    fn a_zip_is_named_after_what_is_in_it() {
        let t = Temp::new("zip-name");
        t.file("v1.0/x", b"x");
        let folder = t.0.join("v1.0").to_string_lossy().into_owned();
        assert_eq!(zip_name(std::slice::from_ref(&folder)), "v1.0");
        assert_eq!(zip_name(&s(&["D:\\Trip\\a.b.txt"])), "a.b");
        assert_eq!(zip_name(&s(&["D:\\Trip\\a.txt", "D:\\Trip\\b.txt"])), "Trip");
        assert_eq!(zip_name(&s(&["D:\\a.txt", "D:\\b.txt"])), "Files");
        let made = only(&[t.file("a.txt", b"a"), folder.clone()], Kind::Any, To::Zip);
        assert_eq!(Path::new(&made).file_name(), Some(format!("{}.zip", t.0.file_name().unwrap().to_string_lossy()).as_ref()));
        assert_eq!(Path::new(&made).parent(), Some(t.0.as_path()));
    }

    #[test]
    fn a_stopped_zip_leaves_nothing() {
        let t = Temp::new("zip-stop");
        let a = t.file("a.txt", &vec![b'a'; 1 << 20]);
        let stop = AtomicBool::new(false);
        let o = convert(&[a], Kind::Any, To::Zip, &How::Usual, &stop, &|_| stop.store(true, Ordering::Relaxed));
        assert_eq!(o, Outcome { stopped: true, ..Default::default() });
        assert_eq!(t.names(), ["a.txt"]);
    }

    #[test]
    fn a_zip_with_a_file_that_cannot_be_read_names_it_and_leaves_nothing() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = Temp::new("zip-locked");
        let files = vec![t.file("a.txt", b"a"), t.file("b.txt", b"b")];
        let _held = OpenOptions::new().read(true).share_mode(0).open(&files[1]).unwrap();
        let o = convert(&files, Kind::Any, To::Zip, &How::Usual, &AtomicBool::new(false), &|_| {});
        assert!(o.made.is_empty());
        assert_eq!(o.why, "This file can't be read: b.txt");
        assert_eq!(t.names(), ["a.txt", "b.txt"]);
    }

    #[test]
    fn files_are_told_apart_by_their_endings() {
        assert_eq!(kind_of("D:\\a.JPG"), Some(Kind::Picture));
        assert_eq!(kind_of("D:\\a.flac"), Some(Kind::Sound));
        assert_eq!(kind_of("D:\\a.mkv"), Some(Kind::Video));
        assert_eq!(kind_of("D:\\a.DOCX"), Some(Kind::Document));
        assert_eq!(kind_of("D:\\a.pdf"), Some(Kind::Pdf));
        assert_eq!(kind_of("D:\\a.csv"), Some(Kind::Sheet));
        assert_eq!(kind_of("D:\\a.ppt"), Some(Kind::Slides));
        assert_eq!(kind_of("D:\\a.exe"), None);
        assert!(endings().all(|e| kind_of(&format!("a.{e}")).is_some()));
        assert_eq!(kind_of("D:\\folder"), None);
    }

    #[test]
    fn a_mixed_lot_goes_by_the_first_that_can_be_converted() {
        let (k, f) = together(&s(&["x.zip", "a.png", "b.mp3", "c.jpg"])).unwrap();
        assert_eq!((k, f), (Kind::Picture, s(&["a.png", "c.jpg"])));
        assert!(together(&s(&["x.zip"])).is_none());
    }

    #[test]
    fn the_format_it_already_has_is_not_offered() {
        let offers = |k, f: &[&str]| offers(k, &s(f), Some(Engine::Office));
        assert!(!offers(Kind::Picture, &["a.jpeg"]).contains(&To::Jpg));
        assert!(offers(Kind::Picture, &["a.jpeg", "b.png"]).contains(&To::Jpg));
        assert_eq!(offers(Kind::Document, &["a.docx"]), [To::Pdf, To::Txt, To::Rtf, To::Jpg, To::Png]);
        assert!(offers(Kind::Document, &["a.doc"]).contains(&To::Docx));
        let film = offers(Kind::Video, &["a.mp4"]);
        assert!(!film.contains(&To::Mp4) && film.contains(&To::Mp4Small) && film.contains(&To::Mp3));
    }

    #[test]
    fn without_an_office_only_what_windows_can_do_is_offered() {
        assert_eq!(offers(Kind::Pdf, &s(&["a.pdf"]), None), [To::Jpg, To::Png]);
        assert!(offers(Kind::Document, &s(&["a.docx"]), None).is_empty());
        assert!(!offers(Kind::Picture, &s(&["a.webp"]), None).is_empty());
        assert!(offers(Kind::Pdf, &s(&["a.pdf"]), Some(Engine::Libre)).contains(&To::Docx));
    }

    #[test]
    fn several_results_get_a_folder_of_their_own() {
        let dir = std::env::temp_dir().join(format!("np-place-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        let go = AtomicBool::new(false);
        let made = |names: &[&str]| -> Vec<Made> {
            let file = |(i, n): (usize, &&str)| {
                let p = dir.join("in").join(format!("{i}"));
                std::fs::write(&p, [i as u8]).unwrap();
                (p, n.to_string())
            };
            names.iter().enumerate().map(file).collect()
        };
        assert_eq!(place(&made(&["Only"]), &dir, "a", "csv", &go).unwrap(), dir.join("a.csv"));
        let pages = place(&made(&[""; 10]), &dir, "a", "png", &go).unwrap();
        assert!(pages == dir.join("a") && pages.join("a 01.png").exists() && pages.join("a 10.png").exists());
        // Names files can't have, and two that end up the same.
        let sheets = place(&made(&["In|Out", "In\"Out"]), &dir, "a", "csv", &go).unwrap();
        assert_eq!(sheets, dir.join("a (2)"));
        assert!(sheets.join("a - In_Out.csv").exists() && sheets.join("a - In_Out (2).csv").exists());
        // Stopped: no half-filled folder stays.
        go.store(true, Ordering::Relaxed);
        assert!(place(&made(&["", ""]), &dir, "b", "png", &go).is_err());
        assert!(std::fs::read_dir(&dir).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().starts_with('b')));
        assert!(std::fs::read_dir(&dir).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().contains(".part")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_is_ever_written_over() {
        let d = Path::new("D:\\x");
        assert_eq!(free_name(d, "a", "png", |_| false), d.join("a.png"));
        let taken = [d.join("a.png"), d.join("a (2).png")];
        assert_eq!(free_name(d, "a", "png", |p| taken.contains(&p.to_path_buf())), d.join("a (3).png"));
    }

    #[test]
    fn a_name_taken_meanwhile_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("np-taken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let part = Unfinished::begin(&dir, "a.png").unwrap();
        std::fs::write(&part.0, b"new").unwrap();
        // Someone else saves under the name while it is being made.
        let taken = dir.join("a.png");
        let raced = std::cell::Cell::new(false);
        let (path, ()) = until_free(&dir, "a", "png", |p| {
            if !raced.replace(true) {
                std::fs::write(&taken, b"theirs").unwrap();
            }
            unsafe { MoveFileExW(&HSTRING::from(part.0.as_path()), &HSTRING::from(p), MOVE_FILE_FLAGS(0)) }.map_err(io::Error::from)
        })
        .unwrap();
        assert_eq!((std::fs::read(&taken).unwrap(), std::fs::read(&path).unwrap()), (b"theirs".to_vec(), b"new".to_vec()));
        let again = Unfinished::begin(&dir, "a.png").unwrap().finish(&dir, "a", "png").unwrap();
        assert!(again.ends_with("a (3).png"));
        // Never finished: gone.
        let p = Unfinished::begin(&dir, "b.png").unwrap();
        let name = p.0.clone();
        drop(p);
        assert!(!name.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pictures_are_converted_beside_the_originals() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let dir = std::env::temp_dir().join(format!("np-convert-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wic = picture::factory().unwrap();
        let files: Vec<String> = ["a.png", "b.png"]
            .map(|n| {
                let p = dir.join(n);
                std::fs::write(&p, picture::encode(&wic, 2, 1, &[9, 9, 9, 255, 0, 0, 0, 0], picture::Format::Png, picture::JPEG_QUALITY).unwrap()).unwrap();
                p.to_string_lossy().into_owned()
            })
            .to_vec();
        let go = AtomicBool::new(false);
        let made = convert(&files, Kind::Picture, To::Jpg, &How::Usual, &go, &|_| {}).made;
        assert_eq!(made.len(), 2);
        assert!(std::fs::read(&made[0]).unwrap().starts_with(&[0xFF, 0xD8]));
        let one = convert(&files, Kind::Picture, To::Pdf, &How::Usual, &go, &|_| {}).made;
        assert_eq!(one.len(), 1);
        assert!(std::fs::read(&one[0]).unwrap().windows(8).any(|w| w == b"/Count 2"));
        // Stopped: nothing new, and no message.
        // A bad one in the middle: the others are made, and it is named.
        let bad = dir.join("bad.png");
        std::fs::write(&bad, b"no picture").unwrap();
        let mixed = [files[0].clone(), bad.to_string_lossy().into_owned(), files[1].clone()];
        let o = convert(&mixed, Kind::Picture, To::Bmp, &How::Usual, &go, &|_| {});
        assert_eq!((o.made.len(), o.failed.as_slice(), o.why.as_str()), (2, &mixed[1..2], UNREADABLE));
        let o = convert(&mixed, Kind::Picture, To::Pdf, &How::Usual, &go, &|_| {});
        assert!(o.made.is_empty() && o.why.ends_with("bad.png"));
        go.store(true, Ordering::Relaxed);
        assert_eq!(convert(&files, Kind::Picture, To::Jpg, &How::Usual, &go, &|_| {}), Outcome { stopped: true, ..Default::default() });
        assert!(files.iter().all(|f| Path::new(f).exists()));
        let left = std::fs::read_dir(&dir).unwrap().flatten().any(|f| f.path().extension().is_some_and(|e| e == "part"));
        assert!(!left, "an unfinished file stayed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Needs Microsoft Office; NP_DOCS is a folder with a.docx, a.pdf, b.xlsx,
    /// c.pptx, lockeda.docx, locked.xlsx and lockedc.pptx.
    #[test]
    #[ignore]
    fn office_converts_documents() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let dir = PathBuf::from(std::env::var("NP_DOCS").expect("NP_DOCS"));
        std::fs::write(dir.join("n.csv"), "চা,10\nকফি,20\n").unwrap();
        std::fs::write(dir.join("n.txt"), "চা and coffee\n").unwrap();
        let go = AtomicBool::new(false);
        let run = |file: &str, to: To| {
            let since = Instant::now();
            let path = dir.join(file).to_string_lossy().into_owned();
            let before = std::fs::read(&path).unwrap();
            let kind = kind_of(&path).unwrap();
            let o = convert(&[path.clone()], kind, to, &How::Usual, &go, &|_| {});
            assert_eq!(std::fs::read(&path).unwrap(), before, "{file} was changed");
            let name = |p: &String| Path::new(p).file_name().unwrap().to_string_lossy().into_owned();
            println!("{file} -> {}: {:?} {} ({} ms)", to.label(), o.made.iter().map(name).collect::<Vec<_>>(), o.why, since.elapsed().as_millis());
            o
        };
        let pairs = [
            ("a.docx", To::Pdf), ("a.docx", To::Txt), ("a.docx", To::Rtf), ("a.docx", To::Jpg), ("n.txt", To::Docx),
            ("a.pdf", To::Docx), ("a.pdf", To::Txt), ("a.pdf", To::Png),
            ("b.xlsx", To::Pdf), ("b.xlsx", To::Csv), ("n.csv", To::Xlsx),
            ("c.pptx", To::Pdf), ("c.pptx", To::Png), ("b.pdf", To::Jpg),
        ];
        for (file, to) in pairs {
            assert_eq!(run(file, to).made.len(), 1, "{file}");
        }
        for file in ["lockeda.docx", "locked.xlsx", "lockedc.pptx"] {
            assert_eq!(run(file, To::Pdf).why, super::super::pages::LOCKED);
        }
        // Stopped while Word is at it.
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(700));
                go.store(true, Ordering::Relaxed);
            });
            let o = run("a.pdf", To::Docx);
            assert!(o.stopped && o.made.is_empty());
        });
    }
}
