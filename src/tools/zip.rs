//! Files and folders into one ZIP, a block at a time, so that the size of what
//! goes in doesn't matter. Explorer and .NET open what comes out.

use std::collections::HashSet;
use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Datelike, Local, TimeZone, Timelike};
use miniz_oxide::deflate::core::CompressorOxide;
use miniz_oxide::deflate::stream::deflate;
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

#[derive(Debug)]
pub enum Trouble {
    Stopped,
    Read(PathBuf, io::Error),
    Write(io::Error),
}

/// Squeezed already: doing it again takes time and gains nothing.
const PACKED: [&str; 18] =
    ["jpg", "jpeg", "png", "gif", "webp", "heic", "mp4", "mov", "mkv", "webm", "mp3", "m4a", "zip", "7z", "rar", "docx", "xlsx", "pptx"];
const STORED: u16 = 0;
const DEFLATED: u16 = 8;

/// One block read and one squeezed: 256 KB together.
const BLOCK: usize = 128 * 1024;

/// A size or place from here on doesn't fit its field, and goes into a long one.
const FULL: u64 = u32::MAX as u64;

const DIRECTORY: u32 = 0x10;

/// A file or folder to put in.
struct Found {
    path: PathBuf,
    /// As the ZIP calls it: with `/`, and a folder's ends in one.
    name: String,
    len: u64,
    modified: Option<SystemTime>,
}

impl Found {
    fn is_folder(&self) -> bool {
        self.name.ends_with('/')
    }
}

/// What both headers of an entry say.
struct Meta {
    name: String,
    /// The "version needed" to read it, the same in both.
    version: u16,
    method: u16,
    time: u16,
    date: u16,
}

/// Fills the empty file `out` with `items`, folders with all that is in them.
/// `progress` hears how far it is (0..=1).
pub fn write(items: &[PathBuf], out: &Path, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<(), Trouble> {
    let found = find(items, out, stop)?;
    let total = found.iter().map(|f| f.len).sum::<u64>().max(1);
    let mut zip = fs::OpenOptions::new().write(true).truncate(true).open(out).map_err(Trouble::Write)?;
    let mut squeezer = Box::<CompressorOxide>::default();
    squeezer.set_format_and_level(DataFormat::Raw, 6);
    let (mut input, mut output) = (vec![0; BLOCK], vec![0; BLOCK]);
    let mut directory = Vec::new();
    let (mut at, mut read) = (0u64, 0u64);

    for entry in &found {
        stopped(stop)?;
        let (time, date) = modified(entry.modified);
        let ending = Path::new(&entry.name).extension().and_then(|e| e.to_str()).unwrap_or_default();
        let stored = entry.is_folder() || PACKED.iter().any(|p| p.eq_ignore_ascii_case(ending));
        let method = if stored { STORED } else { DEFLATED };

        let cannot_read = |e| Trouble::Read(entry.path.clone(), e);
        let mut source = None;
        let mut len = 0;
        if !entry.is_folder() {
            let file = File::open(&entry.path).map_err(cannot_read)?;
            len = file.metadata().map_err(cannot_read)?.len();
            // No more than it holds now: a file that keeps growing would
            // never end, and could outgrow the header written for it.
            source = Some(file.take(len));
        }

        // The sizes and the check sum are only known after the data.
        let long = needs_long(len);
        let meta = Meta { name: entry.name.clone(), version: version_needed(len, at), method, time, date };
        let header = local_header(&meta, 0, 0, 0, long);
        zip.write_all(&header).map_err(Trouble::Write)?;
        let (mut crc, mut size, mut packed) = (!0, 0u64, 0u64);
        if let Some(mut source) = source {
            squeezer.reset();
            loop {
                stopped(stop)?;
                let n = match source.read(&mut input) {
                    Ok(n) => n,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => return Err(cannot_read(e)),
                };
                let block = &input[..n];
                crc = crc32(crc, block);
                size += n as u64;
                packed += if stored {
                    zip.write_all(block).map_err(Trouble::Write)?;
                    n as u64
                } else {
                    let flush = if n == 0 { MZFlush::Finish } else { MZFlush::None };
                    squeeze(&mut squeezer, block, &mut output, flush, &mut zip).map_err(Trouble::Write)?
                };
                if n == 0 {
                    break;
                }
                read += n as u64;
                progress((read as f32 / total as f32).min(1.0));
            }
        }

        let crc = !crc;
        let end = at + header.len() as u64 + packed;
        zip.seek(SeekFrom::Start(at)).map_err(Trouble::Write)?;
        zip.write_all(&local_header(&meta, crc, packed, size, long)).map_err(Trouble::Write)?;
        zip.seek(SeekFrom::Start(end)).map_err(Trouble::Write)?;
        directory.extend(central_header(&meta, crc, packed, size, at, entry.is_folder()));
        at = end;
    }

    let end = ending(found.len() as u64, directory.len() as u64, at);
    zip.write_all(&directory).and_then(|()| zip.write_all(&end)).map_err(Trouble::Write)?;
    progress(1.0);
    Ok(())
}

fn stopped(stop: &AtomicBool) -> Result<(), Trouble> {
    if stop.load(Ordering::Relaxed) { Err(Trouble::Stopped) } else { Ok(()) }
}

/// Everything that goes in, a folder before what is in it. A link to a folder
/// is followed if it was dragged itself; one found inside is left out, as one
/// that points back up would never end.
fn find(items: &[PathBuf], out: &Path, stop: &AtomicBool) -> Result<Vec<Found>, Trouble> {
    let mut found = Vec::new();
    // Where it really is, for a dragged link that leads to it. Some virtual
    // drives can't say; the path alone has to do there.
    let real_out = fs::canonicalize(out).ok();
    let mut taken = HashSet::new();
    for item in items {
        // A whole drive has no name but its letter.
        let base = match item.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => item.to_string_lossy().chars().filter(|c| c.is_alphanumeric()).collect(),
        };
        // A list of what is left to look at, so that depth costs no stack.
        let mut left = vec![(item.clone(), base, true)];
        while let Some((path, mut name, top)) = left.pop() {
            stopped(stop)?;
            if is_out(&path, out, real_out.as_deref()) {
                continue;
            }
            let cannot_read = |e| Trouble::Read(path.clone(), e);
            let meta = match look(&path).map_err(cannot_read)? {
                Some(meta) => meta,
                None if top => fs::metadata(&path).map_err(cannot_read)?,
                None => continue,
            };
            // Within a folder Windows already keeps names apart.
            if top {
                name = unused(&name, meta.is_dir(), &mut taken);
            }
            let mut len = meta.len();
            if meta.is_dir() {
                let mut inside = Vec::new();
                for child in fs::read_dir(&path).map_err(cannot_read)? {
                    // A folder may hold any number.
                    stopped(stop)?;
                    inside.push(child.map_err(cannot_read)?.file_name());
                }
                inside.sort();
                left.extend(inside.iter().rev().map(|child| (path.join(child), format!("{name}/{}", child.to_string_lossy()), false)));
                name.push('/');
                len = 0;
            }
            // The field for a name's length holds no more.
            if name.len() > usize::from(u16::MAX) {
                return Err(cannot_read(ErrorKind::InvalidFilename.into()));
            }
            found.push(Found { path, name, len, modified: meta.modified().ok() });
        }
    }
    Ok(found)
}

/// Whether `path` is the ZIP being written, by its own path or, under the same
/// name, by where it really is.
fn is_out(path: &Path, out: &Path, real_out: Option<&Path>) -> bool {
    path == out || path.file_name() == out.file_name() && real_out.is_some_and(|out| fs::canonicalize(path).is_ok_and(|real| real == out))
}

/// What is at `path`; nothing for a junction or a symbolic link to a folder.
/// Other reparse points, such as OneDrive's files and folders, are not links.
fn look(path: &Path) -> io::Result<Option<Metadata>> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_symlink() {
        Ok(Some(meta))
    } else if meta.file_attributes() & DIRECTORY != 0 {
        Ok(None)
    } else {
        fs::metadata(path).map(Some)
    }
}

/// `name`, or `name (2)` and so on if an item before it has it. Capitals don't
/// count, as they don't where the ZIP is unpacked.
fn unused(name: &str, folder: bool, taken: &mut HashSet<String>) -> String {
    let path = Path::new(name);
    let (stem, ending) = match (path.file_stem(), path.extension()) {
        (Some(stem), Some(ending)) if !folder => (stem.to_string_lossy().into_owned(), format!(".{}", ending.to_string_lossy())),
        _ => (name.to_string(), String::new()),
    };
    let mut free = name.to_string();
    let mut n = 2;
    while !taken.insert(free.to_lowercase()) {
        free = format!("{stem} ({n}){ending}");
        n += 1;
    }
    free
}

/// Squeezes `input` into `to`, and says how many bytes came out.
fn squeeze(squeezer: &mut CompressorOxide, mut input: &[u8], output: &mut [u8], flush: MZFlush, to: &mut File) -> io::Result<u64> {
    let mut written = 0;
    loop {
        let step = deflate(squeezer, input, output, flush);
        to.write_all(&output[..step.bytes_written])?;
        written += step.bytes_written as u64;
        input = &input[step.bytes_consumed..];
        match step.status {
            Ok(MZStatus::StreamEnd) => break,
            // All taken in, and room to spare: nothing is waiting to come out.
            Ok(_) if flush != MZFlush::Finish && input.is_empty() && step.bytes_written < output.len() => break,
            Ok(_) => {}
            // The last call filled the room exactly and nothing was left.
            Err(MZError::Buf) if flush != MZFlush::Finish && input.is_empty() => break,
            Err(e) => return Err(io::Error::other(format!("{e:?}"))),
        }
    }
    Ok(written)
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut bit = 0;
        while bit < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

/// ZIP's check sum, a block at a time: start with `!0` and turn the last over.
fn crc32(crc: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(crc, |c, &b| CRC_TABLE[usize::from(c as u8 ^ b)] ^ (c >> 8))
}

/// When the file was changed, in local time as ZIPs have it.
fn modified(time: Option<SystemTime>) -> (u16, u16) {
    let seconds = time.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    // Kept within 1980..2107 first: Windows can't turn every time into local time.
    let seconds = seconds.clamp(315_532_800, 4_354_819_199) as i64;
    match Local.timestamp_opt(seconds, 0).earliest() {
        Some(t) => dos(t.year(), t.month(), t.day(), t.hour(), t.minute(), t.second()),
        None => dos(1980, 1, 1, 0, 0, 0),
    }
}

/// DOS time and date, which count from 1980 and in steps of two seconds.
fn dos(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> (u16, u16) {
    let (year, month, day, hour, minute, second) = match year {
        ..1980 => (1980, 1, 1, 0, 0, 0),
        1980..=2107 => (year, month, day, hour, minute, second),
        _ => (2107, 12, 31, 23, 59, 58),
    };
    (((hour << 11) | (minute << 5) | (second / 2)) as u16, (((year - 1980) as u32) << 9 | (month << 5) | day) as u16)
}

/// 45 reads the long fields: for a file that may be large, or one that starts
/// far into the ZIP.
fn version_needed(len: u64, offset: u64) -> u16 {
    if needs_long(len) || offset >= FULL { 45 } else { 20 }
}

/// Whether a file of `len` bytes may need long size fields. The header is
/// written before the data, and squeezing can make a file a little longer.
fn needs_long(len: u64) -> bool {
    len.saturating_add(len / 1000 + (1 << 20)) >= FULL
}

fn put16(to: &mut Vec<u8>, v: u16) {
    to.extend(v.to_le_bytes());
}

fn put32(to: &mut Vec<u8>, v: u32) {
    to.extend(v.to_le_bytes());
}

fn put64(to: &mut Vec<u8>, v: u64) {
    to.extend(v.to_le_bytes());
}

/// A number for a short field, all ones when the long one has it.
fn short(v: u64) -> u32 {
    v.min(FULL) as u32
}

/// The fields both headers share, from "version needed" to the sizes.
fn common(to: &mut Vec<u8>, meta: &Meta, crc: u32, packed: u32, size: u32) {
    put16(to, meta.version);
    // Bit 11: the name is UTF-8.
    put16(to, 0x0800);
    put16(to, meta.method);
    put16(to, meta.time);
    put16(to, meta.date);
    put32(to, crc);
    put32(to, packed);
    put32(to, size);
}

/// The extra field with the long numbers, if there are any.
fn long_field(numbers: &[u64]) -> Vec<u8> {
    let mut field = Vec::new();
    if !numbers.is_empty() {
        put16(&mut field, 1);
        put16(&mut field, 8 * numbers.len() as u16);
        numbers.iter().for_each(|&n| put64(&mut field, n));
    }
    field
}

/// What stands before an entry's data. `long` must be the same both times it is
/// written, so that it keeps its length.
fn local_header(meta: &Meta, crc: u32, packed: u64, size: u64, long: bool) -> Vec<u8> {
    let extra = if long { long_field(&[size, packed]) } else { Vec::new() };
    let (packed, size) = if long { (u32::MAX, u32::MAX) } else { (packed as u32, size as u32) };
    let mut h = Vec::new();
    put32(&mut h, 0x0403_4b50);
    common(&mut h, meta, crc, packed, size);
    put16(&mut h, meta.name.len() as u16);
    put16(&mut h, extra.len() as u16);
    h.extend(meta.name.as_bytes());
    h.extend(extra);
    h
}

/// An entry's line in the directory at the end.
fn central_header(meta: &Meta, crc: u32, packed: u64, size: u64, offset: u64, folder: bool) -> Vec<u8> {
    let long: Vec<u64> = [size, packed, offset].into_iter().filter(|&n| n >= FULL).collect();
    let extra = long_field(&long);
    let mut h = Vec::new();
    put32(&mut h, 0x0201_4b50);
    // Made by: DOS attributes, ZIP 4.5.
    put16(&mut h, 45);
    common(&mut h, meta, crc, short(packed), short(size));
    put16(&mut h, meta.name.len() as u16);
    put16(&mut h, extra.len() as u16);
    // No comment, the first disk, nothing about the inside.
    h.extend([0; 6]);
    put32(&mut h, if folder { DIRECTORY } else { 0 });
    put32(&mut h, short(offset));
    h.extend(meta.name.as_bytes());
    h.extend(extra);
    h
}

/// What closes the ZIP: where the directory is and how much is in it.
fn ending(count: u64, size: u64, offset: u64) -> Vec<u8> {
    let mut e = Vec::new();
    if count >= u64::from(u16::MAX) || size >= FULL || offset >= FULL {
        put32(&mut e, 0x0606_4b50);
        put64(&mut e, 44);
        put16(&mut e, 45);
        put16(&mut e, 45);
        put32(&mut e, 0);
        put32(&mut e, 0);
        put64(&mut e, count);
        put64(&mut e, count);
        put64(&mut e, size);
        put64(&mut e, offset);
        put32(&mut e, 0x0706_4b50);
        put32(&mut e, 0);
        put64(&mut e, offset + size);
        put32(&mut e, 1);
    }
    let few = count.min(u64::from(u16::MAX)) as u16;
    put32(&mut e, 0x0605_4b50);
    put32(&mut e, 0);
    put16(&mut e, few);
    put16(&mut e, few);
    put32(&mut e, short(size));
    put32(&mut e, short(offset));
    put16(&mut e, 0);
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;

    /// A folder of the test's own, gone when the test ends.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("np-zip-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }

        fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            path
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Zips `items` into a new file in `dir`, as the converter will.
    fn zipped(dir: &Path, items: &[PathBuf]) -> Result<PathBuf, Trouble> {
        let out = dir.join("out.zip.part");
        fs::write(&out, b"").unwrap();
        write(items, &out, &AtomicBool::new(false), &|_| {})?;
        Ok(out)
    }

    struct Entry {
        name: String,
        flags: u16,
        method: u16,
        crc: u32,
        bytes: Vec<u8>,
    }

    fn u16_at(b: &[u8], at: usize) -> u16 {
        u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
    }

    fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    /// Reads a small ZIP back by its central directory.
    fn read(path: &Path) -> Vec<Entry> {
        let zip = fs::read(path).unwrap();
        let end = zip.len() - 22;
        assert_eq!(u32_at(&zip, end), 0x0605_4b50);
        let mut at = u32_at(&zip, end + 16) as usize;
        (0..u16_at(&zip, end + 10))
            .map(|_| {
                assert_eq!(u32_at(&zip, at), 0x0201_4b50);
                let (flags, method, crc) = (u16_at(&zip, at + 8), u16_at(&zip, at + 10), u32_at(&zip, at + 16));
                let (packed, size) = (u32_at(&zip, at + 20) as usize, u32_at(&zip, at + 24) as usize);
                let name_len = u16_at(&zip, at + 28) as usize;
                let name = String::from_utf8(zip[at + 46..at + 46 + name_len].to_vec()).unwrap();
                let local = u32_at(&zip, at + 42) as usize;
                assert_eq!(u32_at(&zip, local), 0x0403_4b50);
                // The local header was filled in after the data.
                assert_eq!(u32_at(&zip, local + 14), crc);
                assert_eq!(u32_at(&zip, local + 18) as usize, packed);
                assert_eq!(u32_at(&zip, local + 22) as usize, size);
                let data = local + 30 + u16_at(&zip, local + 26) as usize + u16_at(&zip, local + 28) as usize;
                let data = &zip[data..data + packed];
                let bytes = match method {
                    0 => data.to_vec(),
                    8 => miniz_oxide::inflate::decompress_to_vec(data).unwrap(),
                    m => panic!("method {m}"),
                };
                assert_eq!(bytes.len(), size);
                at += 46 + name_len + u16_at(&zip, at + 30) as usize + u16_at(&zip, at + 32) as usize;
                Entry { name, flags, method, crc, bytes }
            })
            .collect()
    }

    fn names(entries: &[Entry]) -> Vec<&str> {
        let mut names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        names.sort_unstable();
        names
    }

    /// Bytes that squeeze well but not to nothing, longer than several blocks.
    fn text(len: usize) -> Vec<u8> {
        (0..len).map(|i| b'a' + (i % 7 + i / 1000 % 11) as u8).collect()
    }

    /// Bytes that don't squeeze.
    fn noise(len: usize) -> Vec<u8> {
        let mut x = 0x2545_F491u32;
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x >> 24) as u8
            })
            .collect()
    }

    #[test]
    fn the_check_sum_is_the_usual_one() {
        assert_eq!(!crc32(!0, b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn what_goes_in_comes_out() {
        let t = Temp::new("in-out");
        let mut items = vec![
            t.file("big.txt", &text(100_000)),
            t.file("empty.txt", b""),
            t.file("صورة عيد.txt", "عيد".as_bytes()),
            t.file("-a.txt", b"a"),
            t.file("@b.txt", b"b"),
            // Longer than a block, and grows when squeezed.
            t.file("noise.bin", &noise(700_000)),
        ];
        t.file("folder/inside.txt", b"inside");
        fs::create_dir(t.0.join("folder/hollow")).unwrap();
        items.push(t.0.join("folder"));

        let got = read(&zipped(&t.0, &items).unwrap());
        assert_eq!(
            names(&got),
            ["-a.txt", "@b.txt", "big.txt", "empty.txt", "folder/", "folder/hollow/", "folder/inside.txt", "noise.bin", "صورة عيد.txt"]
        );
        for e in &got {
            assert!(!e.name.starts_with('.'), "{}", e.name);
            assert_eq!(e.flags & 0x0800, 0x0800, "{}", e.name);
            assert_eq!(e.crc, !crc32(!0, &e.bytes), "{}", e.name);
            if !e.name.ends_with('/') {
                assert!(e.bytes == fs::read(t.0.join(&e.name)).unwrap(), "{}", e.name);
            }
        }
    }

    #[test]
    fn pictures_are_stored_and_text_is_squeezed() {
        let t = Temp::new("methods");
        let items = [t.file("a.JPG", &text(5000)), t.file("b.txt", &text(5000))];
        let got = read(&zipped(&t.0, &items).unwrap());
        assert_eq!(got.iter().map(|e| e.method).collect::<Vec<_>>(), [0, 8]);
    }

    #[test]
    fn two_of_one_name_are_both_kept() {
        let t = Temp::new("twice");
        let items = [t.file("1/a.txt", b"first"), t.file("2/A.txt", b"second"), t.file("3/a.txt", b"third")];
        let mut folders = Vec::new();
        for d in ["4", "5"] {
            t.file(&format!("{d}/v1.0/x"), d.as_bytes());
            folders.push(t.0.join(d).join("v1.0"));
        }
        let got = read(&zipped(&t.0, &[items.to_vec(), folders].concat()).unwrap());
        assert_eq!(names(&got), ["A (2).txt", "a (3).txt", "a.txt", "v1.0 (2)/", "v1.0 (2)/x", "v1.0/", "v1.0/x"]);
        assert_eq!(got.iter().find(|e| e.name == "A (2).txt").unwrap().bytes, b"second");
    }

    #[test]
    fn progress_goes_up_to_the_whole() {
        let t = Temp::new("progress");
        let items = [t.file("a.txt", &text(600_000)), t.file("b.jpg", &text(400_000))];
        let out = t.file("out.zip.part", b"");
        let seen = Mutex::new(Vec::new());
        write(&items, &out, &AtomicBool::new(false), &|p| seen.lock().unwrap().push(p)).unwrap();
        let seen = seen.into_inner().unwrap();
        assert!(seen.len() > 2 && seen.is_sorted(), "{seen:?}");
        assert_eq!(seen.last(), Some(&1.0));
    }

    #[test]
    fn a_stopped_one_says_so() {
        let t = Temp::new("stopped");
        let items = [t.file("a.txt", b"a")];
        let out = t.file("out.zip.part", b"");
        let got = write(&items, &out, &AtomicBool::new(true), &|_| {});
        assert!(matches!(got, Err(Trouble::Stopped)), "{got:?}");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_named() {
        let t = Temp::new("locked");
        let items = [t.file("a.txt", b"a"), t.file("b.txt", b"b")];
        let _held = fs::OpenOptions::new().read(true).share_mode(0).open(&items[1]).unwrap();
        match zipped(&t.0, &items) {
            Err(Trouble::Read(path, _)) => assert_eq!(path, items[1]),
            other => panic!("{other:?}"),
        }
    }

    fn junction(link: &Path, to: &Path) {
        let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(to).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    }

    #[test]
    fn a_dragged_link_to_a_folder_goes_in_under_its_name() {
        let t = Temp::new("dragged-link");
        t.file("real/inside.txt", b"inside");
        t.file("other/more.txt", b"more");
        junction(&t.0.join("real").join("further"), &t.0.join("other"));
        let link = t.0.join("shortcut");
        junction(&link, &t.0.join("real"));
        let got = read(&zipped(&t.0, &[link]).unwrap());
        // The link found inside stays out.
        assert_eq!(names(&got), ["shortcut/", "shortcut/inside.txt"]);
    }

    #[test]
    fn a_dragged_link_to_where_the_zip_is_made_does_not_take_it_in() {
        let t = Temp::new("link-itself");
        t.file("here/a.txt", b"a");
        let out = t.file("here/out.zip.part", b"");
        let link = t.0.join("link");
        junction(&link, &t.0.join("here"));
        write(&[link], &out, &AtomicBool::new(false), &|_| {}).unwrap();
        assert_eq!(names(&read(&out)), ["link/", "link/a.txt"]);
    }

    #[test]
    fn stopping_in_the_middle_of_a_file_reads_no_further() {
        let t = Temp::new("mid-file");
        let items = [t.file("a.txt", &text(5 * BLOCK))];
        let out = t.file("out.zip.part", b"");
        let stop = AtomicBool::new(false);
        let seen = Mutex::new(Vec::new());
        let got = write(&items, &out, &stop, &|p| {
            seen.lock().unwrap().push(p);
            stop.store(true, Ordering::Relaxed);
        });
        assert!(matches!(got, Err(Trouble::Stopped)), "{got:?}");
        assert_eq!(seen.into_inner().unwrap(), [0.2]);
    }

    #[test]
    fn a_link_to_a_folder_found_inside_is_not_followed() {
        let t = Temp::new("junction");
        t.file("folder/inside.txt", b"inside");
        junction(&t.0.join("folder").join("back"), &t.0);
        let got = read(&zipped(&t.0, &[t.0.join("folder")]).unwrap());
        assert_eq!(names(&got), ["folder/", "folder/inside.txt"]);
    }

    #[test]
    fn the_zip_being_written_is_not_put_into_itself() {
        let t = Temp::new("itself");
        t.file("folder/inside.txt", b"inside");
        let out = t.file("folder/out.zip.part", b"");
        write(&[t.0.join("folder")], &out, &AtomicBool::new(false), &|_| {}).unwrap();
        assert_eq!(names(&read(&out)), ["folder/", "folder/inside.txt"]);
    }

    #[test]
    fn a_drive_that_cannot_say_where_a_file_really_is_still_knows_the_zip_by_its_path() {
        let out = Path::new("Q:\\here\\out.zip.part");
        assert!(is_out(out, out, None));
        assert!(!is_out(Path::new("Q:\\there\\out.zip.part"), out, None));
    }

    #[test]
    fn large_sizes_get_the_long_fields() {
        const FIVE_GB: u64 = 5 << 30;
        const FULL: u32 = u32::MAX;
        assert!(!needs_long(3 << 30));
        // Squeezing can make a file a little longer than it was.
        assert!(needs_long(u64::from(u32::MAX) - 100_000));
        assert!(needs_long(FIVE_GB));

        let meta = Meta { name: "a".into(), version: 45, method: 8, time: 0, date: 0 };
        let h = local_header(&meta, 7, FIVE_GB + 1, FIVE_GB, true);
        assert_eq!(u16_at(&h, 4), 45);
        assert_eq!((u32_at(&h, 18), u32_at(&h, 22)), (FULL, FULL));
        assert_eq!((u16_at(&h, 28), h.len()), (20, 30 + 1 + 20));
        assert_eq!((u16_at(&h, 31), u16_at(&h, 33)), (1, 16));
        assert_eq!(h[35..43], FIVE_GB.to_le_bytes());
        assert_eq!(h[43..51], (FIVE_GB + 1).to_le_bytes());
        // The same length whatever the numbers, so it can be written again.
        assert_eq!(local_header(&meta, 0, 0, 0, true).len(), h.len());

        let c = central_header(&meta, 7, 100, 200, FIVE_GB, false);
        assert_eq!((u32_at(&c, 20), u32_at(&c, 24), u32_at(&c, 42)), (100, 200, FULL));
        assert_eq!((u16_at(&c, 47), u16_at(&c, 49)), (1, 8));
        assert_eq!(c[51..59], FIVE_GB.to_le_bytes());
        let c = central_header(&meta, 7, FIVE_GB + 1, FIVE_GB, 9, false);
        assert_eq!((u32_at(&c, 20), u32_at(&c, 24), u32_at(&c, 42)), (FULL, FULL, 9));
        assert_eq!((u16_at(&c, 49), c.len()), (16, 46 + 1 + 20));
        assert_eq!(c[51..59], FIVE_GB.to_le_bytes());
    }

    #[test]
    fn both_headers_need_the_same_version() {
        const FIVE_GB: u64 = 5 << 30;
        assert_eq!(version_needed(3, 0), 20);
        assert_eq!(version_needed(FIVE_GB, 0), 45);
        // A small file that starts far into the ZIP.
        assert_eq!(version_needed(3, FIVE_GB), 45);
        let meta = Meta { name: "a".into(), version: version_needed(3, FIVE_GB), method: 8, time: 0, date: 0 };
        let local = local_header(&meta, 0, 3, 3, false);
        let central = central_header(&meta, 0, 3, 3, FIVE_GB, false);
        assert_eq!((u16_at(&local, 4), u16_at(&central, 6)), (45, 45));
    }

    #[test]
    fn many_entries_or_a_far_directory_get_the_long_ending() {
        assert_eq!(ending(3, 100, 200).len(), 22);
        for (count, size, at) in [(70_000, 100, 200), (3, 100, 5 << 30), (3, 5 << 30, 200)] {
            let e = ending(count, size, at);
            assert_eq!(e.len(), 56 + 20 + 22);
            assert_eq!(u32_at(&e, 0), 0x0606_4b50);
            assert_eq!(e[32..40], count.to_le_bytes());
            assert_eq!(e[40..48], size.to_le_bytes());
            assert_eq!(e[48..56], at.to_le_bytes());
            assert_eq!(u32_at(&e, 56), 0x0706_4b50);
            assert_eq!(e[64..72], (at + size).to_le_bytes());
            assert_eq!(u32_at(&e, 76), 0x0605_4b50);
        }
        assert_eq!(u16_at(&ending(70_000, 100, 200), 86), u16::MAX);
    }

    #[test]
    fn times_are_written_as_dos_had_them() {
        assert_eq!(dos(2026, 12, 25, 21, 13, 31), ((21 << 11) | (13 << 5) | 15, (46 << 9) | (12 << 5) | 25));
        // Nothing before 1980 can be said.
        assert_eq!(dos(1601, 1, 1, 5, 0, 0), (0, (1 << 5) | 1));
    }

    #[test]
    #[ignore = "starts PowerShell and Explorer's ZIP folder; writes .tmp\\zip and removes it"]
    fn explorer_and_dotnet_open_it() {
        let t = Temp(Path::new(env!("CARGO_MANIFEST_DIR")).join(".tmp").join("zip"));
        let _ = fs::remove_dir_all(&t.0);
        let items = [
            t.file("in/big.txt", &text(100_000)),
            t.file("in/empty.txt", b""),
            t.file("in/صورة عيد.txt", "عيد".as_bytes()),
            t.file("in/-a.txt", b"a"),
            t.file("in/@b.txt", b"b"),
            t.file("in/photo.jpg", &noise(300_000)),
            t.0.join("in").join("مجلد"),
        ];
        t.file("in/مجلد/داخل.txt", b"inside");
        fs::create_dir(t.0.join("in/مجلد/hollow")).unwrap();
        let zip = t.0.join("all.zip");
        fs::write(&zip, b"").unwrap();
        write(&items, &zip, &AtomicBool::new(false), &|_| {}).unwrap();

        // Both unpack it; we compare what they made with what went in.
        let script = r#"
            $ErrorActionPreference = 'Stop'
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            [IO.Compression.ZipFile]::ExtractToDirectory($env:NP_ZIP, $env:NP_NET)
            New-Item -ItemType Directory $env:NP_SHELL | Out-Null
            $shell = New-Object -ComObject Shell.Application
            $from = $shell.NameSpace($env:NP_ZIP)
            if ($null -eq $from) { throw 'Explorer cannot open it' }
            $shell.NameSpace($env:NP_SHELL).CopyHere($from.Items(), 1556)
            $want = [int]$env:NP_FILES
            for ($i = 0; $i -lt 200; $i++) {
                if (@(Get-ChildItem -LiteralPath $env:NP_SHELL -Recurse -File).Count -ge $want) { break }
                Start-Sleep -Milliseconds 100
            }
            Start-Sleep -Seconds 1
        "#;
        let (net, shell) = (t.0.join("net"), t.0.join("shell"));
        let ran = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("NP_ZIP", &zip)
            .env("NP_NET", &net)
            .env("NP_SHELL", &shell)
            .env("NP_FILES", "7")
            .output()
            .unwrap();
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        for out in [net, shell] {
            let got = tree(&out);
            assert_eq!(got, tree(&t.0.join("in")), "{}", out.display());
            println!("{}: {} files and folders as they went in", out.display(), got.len());
        }
    }

    /// Every file and folder under `dir`, with the files' bytes.
    fn tree(dir: &Path) -> std::collections::BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut out = std::collections::BTreeMap::new();
        let mut left = vec![dir.to_path_buf()];
        while let Some(folder) = left.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(dir).unwrap().to_path_buf();
                if path.is_dir() {
                    out.insert(name, None);
                    left.push(path);
                } else {
                    out.insert(name, Some(fs::read(&path).unwrap()));
                }
            }
        }
        out
    }
}
