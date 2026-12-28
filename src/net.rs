//! The few requests Rafiqi makes to the internet, each for something the
//! user asked for (lyrics, weather, wallpapers). No cookies and nothing in
//! Windows' web cache; what is kept, the callers keep in the data folder.

use windows::Foundation::Uri;
use windows::Storage::Streams::{DataReader, InputStreamOptions};
use windows::Web::Http::Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior};
use windows::Web::Http::{HttpClient, HttpCompletionOption, HttpResponseMessage};
use windows::Win32::Security::Cryptography::{BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, Result};

use crate::log;

const USER_AGENT: &str = "Rafiqi";
/// Larger answers are refused.
const MAX_BYTES: u32 = 40 * 1024 * 1024;

pub struct Net(HttpClient);

impl Net {
    pub fn new() -> Result<Net> {
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowUI(false)?;
        // Windows' own unpacking fails on the weather service's compressed
        // answers (0x80072F8F: decoding failed), so plain ones are asked for.
        filter.SetAutomaticDecompression(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        let cache = filter.CacheControl()?;
        cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        let client = HttpClient::Create(&filter)?;
        client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from(USER_AGENT))?;
        Ok(Net(client))
    }

    /// The answer, when the server gave one ("not found" and the like: `None`).
    fn get(&self, url: &str) -> Result<Option<HttpResponseMessage>> {
        let resp = self.0.GetAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.join()?;
        Ok(resp.IsSuccessStatusCode()?.then_some(resp))
    }

    pub fn json(&self, url: &str) -> Result<Option<serde_json::Value>> {
        let Some(resp) = self.get(url)? else { return Ok(None) };
        let body = resp.Content()?.ReadAsStringAsync()?.join()?;
        Ok(serde_json::from_str(&body.to_string_lossy()).ok())
    }

    pub fn bytes(&self, url: &str) -> Result<Option<Vec<u8>>> {
        self.bytes_up_to(url, MAX_BYTES)
    }

    /// Writes the answer into `file` when it has the SHA-256 `sha` (hex),
    /// telling `got` how many bytes have come.
    pub fn download(&self, url: &str, file: &std::path::Path, sha: &str, mut got: impl FnMut(u64)) -> std::io::Result<()> {
        use std::io::{Error, Write};
        let other = |e: windows::core::Error| Error::other(e);
        let resp = self.0.GetWithOptionAsync(&Uri::CreateUri(&HSTRING::from(url)).map_err(other)?, HttpCompletionOption::ResponseHeadersRead).map_err(other)?.join().map_err(other)?;
        if !resp.IsSuccessStatusCode().map_err(other)? {
            return Err(Error::other("the server didn't give the file"));
        }
        let stream = resp.Content().map_err(other)?.ReadAsInputStreamAsync().map_err(other)?.join().map_err(other)?;
        let reader = DataReader::CreateDataReader(&stream).map_err(other)?;
        reader.SetInputStreamOptions(InputStreamOptions::Partial).map_err(other)?;
        // Under another name until it is whole and right.
        let part = file.with_extension("part");
        let mut out = std::fs::File::create(&part)?;
        let mut hash = Sha256::new().map_err(other)?;
        let mut count = 0;
        loop {
            let n = reader.LoadAsync(PIECE).map_err(other)?.join().map_err(other)?;
            if n == 0 {
                break;
            }
            let mut piece = vec![0u8; n as usize];
            reader.ReadBytes(&mut piece).map_err(other)?;
            hash.add(&piece).map_err(other)?;
            out.write_all(&piece)?;
            count += u64::from(n);
            got(count);
        }
        drop(out);
        if !hash.hex().map_err(other)?.eq_ignore_ascii_case(sha) {
            let _ = std::fs::remove_file(&part);
            return Err(Error::other("the file isn't the expected one"));
        }
        std::fs::rename(part, file)
    }

    /// The answer's bytes, when there are at most `most` of them.
    pub fn bytes_up_to(&self, url: &str, most: u32) -> Result<Option<Vec<u8>>> {
        // Only the headers first: the body is read below, a piece at a time.
        let resp = self.0.GetWithOptionAsync(&Uri::CreateUri(&HSTRING::from(url))?, HttpCompletionOption::ResponseHeadersRead)?.join()?;
        if !resp.IsSuccessStatusCode()? {
            return Ok(None);
        }
        // Refused before reading, when the server says how long it is.
        let said = resp.Content()?.Headers()?.ContentLength().ok().and_then(|n| n.Value().ok());
        if said.is_some_and(|n| n > u64::from(most)) {
            return Ok(None);
        }
        let reader = DataReader::CreateDataReader(&resp.Content()?.ReadAsInputStreamAsync()?.join()?)?;
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        read_capped(
            || {
                let n = reader.LoadAsync(PIECE)?.join()?;
                let mut piece = vec![0u8; n as usize];
                reader.ReadBytes(&mut piece)?;
                Ok(piece)
            },
            most,
        )
    }
}

/// SHA-256 of bytes that come in pieces.
struct Sha256(BCRYPT_HASH_HANDLE);

impl Sha256 {
    fn new() -> Result<Sha256> {
        let mut h = BCRYPT_HASH_HANDLE::default();
        unsafe { BCryptCreateHash(BCRYPT_ALG_HANDLE(BCRYPT_SHA256_ALG_HANDLE.0), &mut h, None, None, 0).ok()? };
        Ok(Sha256(h))
    }

    fn add(&mut self, data: &[u8]) -> Result<()> {
        unsafe { BCryptHashData(self.0, data, 0).ok() }
    }

    fn hex(&mut self) -> Result<String> {
        let mut out = [0u8; 32];
        unsafe { BCryptFinishHash(self.0, &mut out, 0).ok()? };
        Ok(out.iter().map(|b| format!("{b:02x}")).collect())
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        unsafe {
            let _ = BCryptDestroyHash(self.0);
        }
    }
}

/// How much of an answer is read at a time.
const PIECE: u32 = 64 * 1024;

/// The pieces `next` gives until an empty one, or `None` as soon as they
/// come to more than `most` bytes (the rest is never read).
fn read_capped(mut next: impl FnMut() -> Result<Vec<u8>>, most: u32) -> Result<Option<Vec<u8>>> {
    let mut out = Vec::new();
    loop {
        let piece = next()?;
        if piece.is_empty() {
            return Ok(Some(out));
        }
        out.extend_from_slice(&piece);
        if out.len() > most as usize {
            return Ok(None);
        }
    }
}

/// Runs `job` on a thread of its own, ready for `Net`.
pub fn spawn(name: &str, job: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new().name(name.into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        job();
    });
    if let Err(e) = spawned {
        log::debug(&format!("{name} thread failed: {e}"));
    }
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_too_long_is_given_up_without_reading_the_rest() {
        let mut asked = 0;
        let got = read_capped(
            || {
                asked += 1;
                Ok(vec![7u8; 4])
            },
            10,
        );
        assert_eq!(got.unwrap(), None);
        assert_eq!(asked, 3, "stopped at the chunk that went over");
        let mut parts = vec![vec![1u8, 2], vec![3], vec![]].into_iter();
        assert_eq!(read_capped(|| Ok(parts.next().unwrap_or_default()), 3).unwrap(), Some(vec![1, 2, 3]), "exactly the most is fine");
    }

    #[test]
    fn pieces_hash_like_the_whole() {
        let mut h = Sha256::new().unwrap();
        h.add(b"a").unwrap();
        h.add(b"bc").unwrap();
        assert_eq!(h.hex().unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn query_values_are_percent_encoded() {
        assert_eq!(url_encode("AC/DC & Me ü"), "AC%2FDC%20%26%20Me%20%C3%BC");
        assert_eq!(url_encode("a-b_c.d~"), "a-b_c.d~");
    }
}
