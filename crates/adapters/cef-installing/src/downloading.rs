//! Downloading a release, checking it and putting it in its folder.

use crate::folder::{root, Lock, LIBRARY};
use crate::release::{Release, Sum};
use bzip2::read::MultiBzDecoder;
use sha1::Digest;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Who publishes CEF's builds.
const SOURCE: &str = "https://cef-builds.spotifycdn.com";
const WAIT: Duration = Duration::from_secs(30);
const MOST_OF_INDEX: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Downloading { received: u64, total: u64 },
    Unpacking,
}

fn agent(only_https: bool) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(only_https)
        .timeout_connect(Some(WAIT))
        .timeout_recv_response(Some(WAIT))
        // The same for everyone: it says nothing of who asks.
        .user_agent("telier")
        .build()
        .into()
}

/// What is asked for, from where it is published; the tests say another
/// place, in this computer.
fn get(path: &str) -> Result<ureq::Body, String> {
    let local = std::env::var("TELIER_CEF_SOURCE").ok().filter(|place| place.starts_with("http://127.0.0.1:"));
    let agent = agent(local.is_none());
    let url = format!("{}/{}", local.as_deref().unwrap_or(SOURCE), path.replace('+', "%2B"));
    Ok(agent.get(&url).call().map_err(|error| error.to_string())?.into_body())
}

/// The index of what there is.
pub fn index() -> Result<String, String> {
    let mut body = get("index.json")?;
    body.with_config().limit(MOST_OF_INDEX).read_to_string().map_err(|error| error.to_string())
}

/// Downloads `release` and puts it in its folder, telling how it goes to
/// `tell`, which says whether to go on. Returns whether it ended: not, if it
/// was told to stop.
pub fn install(release: &Release, _lock: &Lock, mut tell: impl FnMut(Progress) -> bool) -> Result<bool, String> {
    let root = root().ok_or("there is no folder for it")?;
    let said = |error: std::io::Error| error.to_string();
    // What another one left half done.
    for entry in std::fs::read_dir(&root).map_err(said)?.flatten() {
        if entry.file_name().to_string_lossy().starts_with("download.") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let work = root.join(format!("download.{}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(said)?;
    let result = install_in(&work, &root, release, &mut tell);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn install_in(
    work: &Path,
    root: &Path,
    release: &Release,
    tell: &mut impl FnMut(Progress) -> bool,
) -> Result<bool, String> {
    let said = |error: std::io::Error| error.to_string();
    let archive = work.join("archive");
    let body = get(&format!("{}.tar.bz2", release.archive()))?;
    let file = File::create(&archive).map_err(said)?;
    if !download(body.into_reader(), file, release, tell)? {
        return Ok(false);
    }
    tell(Progress::Unpacking);
    let whole = work.join("whole");
    std::fs::create_dir_all(&whole).map_err(said)?;
    unpack(BufReader::new(File::open(&archive).map_err(said)?), &whole)?;
    let library = whole.join(LIBRARY);
    if !library.is_file() {
        return Err("what was downloaded is not CEF".into());
    }
    // On Windows, the symbols are not in the library.
    if cfg!(unix) {
        strip(&library);
    }
    // Whole, or not there.
    let place = root.join(&release.build);
    if place.exists() {
        std::fs::remove_dir_all(&place).map_err(said)?;
    }
    std::fs::rename(&whole, &place).map_err(said)?;
    Ok(true)
}

enum Summing {
    Sha256(sha2::Sha256),
    Sha1(sha1::Sha1),
}

impl Summing {
    fn add(&mut self, bytes: &[u8]) {
        match self {
            Self::Sha256(sum) => sum.update(bytes),
            Self::Sha1(sum) => sum.update(bytes),
        }
    }

    fn end(self) -> Sum {
        let text = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        match self {
            Self::Sha256(sum) => Sum::Sha256(text(&sum.finalize())),
            Self::Sha1(sum) => Sum::Sha1(text(&sum.finalize())),
        }
    }
}

/// Writes what is read, and checks that it is the release. Returns whether
/// it ended.
fn download(
    mut from: impl Read,
    to: impl Write,
    release: &Release,
    tell: &mut impl FnMut(Progress) -> bool,
) -> Result<bool, String> {
    let mut to = BufWriter::new(to);
    let mut sum = match release.sum {
        Sum::Sha256(_) => Summing::Sha256(sha2::Sha256::default()),
        Sum::Sha1(_) => Summing::Sha1(sha1::Sha1::default()),
    };
    let (mut received, total) = (0, release.size);
    let mut bytes = vec![0; 256 * 1024];
    loop {
        if !tell(Progress::Downloading { received, total }) {
            return Ok(false);
        }
        let count = from.read(&mut bytes).map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        received += count as u64;
        if received > total {
            return Err("it is longer than it should be".into());
        }
        sum.add(&bytes[..count]);
        to.write_all(&bytes[..count]).map_err(|error| error.to_string())?;
    }
    to.flush().map_err(|error| error.to_string())?;
    if received != total || sum.end() != release.sum {
        return Err("what was downloaded is not what it should be".into());
    }
    Ok(true)
}

/// Takes out of the archive what the engine runs on: the library and what it
/// reads, all in one folder, and its licenses.
fn unpack(archive: impl Read, whole: &Path) -> Result<(), String> {
    let said = |error: std::io::Error| error.to_string();
    let mut archive = tar::Archive::new(MultiBzDecoder::new(archive));
    for entry in archive.entries().map_err(said)? {
        let mut entry = entry.map_err(said)?;
        let path = entry.path().map_err(said)?.into_owned();
        let Some(place) = place_of(&path).filter(|_| entry.header().entry_type().is_file()) else { continue };
        let place = whole.join(place);
        if let Some(folder) = place.parent() {
            std::fs::create_dir_all(folder).map_err(said)?;
        }
        entry.unpack(&place).map_err(said)?;
    }
    Ok(())
}

/// Where a file of the archive goes, if it does: nothing out of the folder.
fn place_of(path: &Path) -> Option<PathBuf> {
    let parts: Vec<&str> = path
        .components()
        .filter(|part| *part != Component::CurDir)
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Option<_>>()?;
    match parts.as_slice() {
        // Only for systems that need it installed as root.
        [_, "Release", "chrome-sandbox"] => None,
        [_, "Release" | "Resources", rest @ ..] if !rest.is_empty() => Some(rest.iter().collect()),
        [_, name @ ("LICENSE.txt" | "CREDITS.html")] => Some(PathBuf::from(name)),
        _ => None,
    }
}

/// Its symbols are most of it; without the program that takes them out, they
/// stay.
fn strip(library: &Path) {
    let _ = Command::new("strip").arg(library).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(size: u64, sum: Sum) -> Release {
        Release { version: vec![1, 0, 0], build: "1.0.0+a".into(), size, sum }
    }

    #[test]
    fn only_what_it_should_be() {
        let abc256 = Sum::Sha256("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into());
        let abc1 = Sum::Sha1("a9993e364706816aba3e25717850c26c9cd0d89d".into());
        let mut go_on = |_: Progress| true;
        let mut try_it = |size: u64, sum: &Sum| {
            let mut written = Vec::new();
            download(&b"abc"[..], &mut written, &release(size, sum.clone()), &mut go_on).map(|ended| (ended, written))
        };
        assert_eq!(try_it(3, &abc256), Ok((true, b"abc".to_vec())));
        assert_eq!(try_it(3, &abc1), Ok((true, b"abc".to_vec())));
        assert!(try_it(2, &abc256).is_err() && try_it(4, &abc256).is_err());
        assert!(try_it(3, &Sum::Sha1("0".repeat(40))).is_err());
    }

    #[test]
    fn stopping_it() {
        let stopped = download(&b"abc"[..], Vec::new(), &release(3, Sum::Sha1(String::new())), &mut |_| false);
        assert_eq!(stopped, Ok(false));
    }

    #[test]
    fn what_is_taken_out() {
        let place = |path: &str| place_of(Path::new(path)).map(|place| place.to_string_lossy().into_owned());
        assert_eq!(place("cef/Release/libcef.so").as_deref(), Some("libcef.so"));
        assert_eq!(
            place("./cef/Resources/locales/es.pak").map(|place| place.replace('\\', "/")).as_deref(),
            Some("locales/es.pak")
        );
        assert_eq!(place("cef/LICENSE.txt").as_deref(), Some("LICENSE.txt"));
        for path in
            ["cef/include/a.h", "cef/Release", "cef/Release/../../a", "/cef/Release/a", "cef/Release/chrome-sandbox"]
        {
            assert_eq!(place(path), None, "{path}");
        }
    }
}
