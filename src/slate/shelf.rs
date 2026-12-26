//! A finished loop kept in a file until it plays. A soft 1080p loop is
//! several megabytes, a setup keeps one per delay and quality, and most
//! never go on air: memory is for the game.

use super::{Interval, SlateLoop, StreamShape};
use crate::sync::Mutex;
use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Result, Seek, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

/// A loop in a file of its own, which goes when this does (or when the
/// app ends, however it ends).
pub struct ShelvedLoop {
    file: Mutex<File>,
    shape: StreamShape,
    /// The size of every sample of each interval, in the file's order: the
    /// two keyframes, then the deltas.
    intervals: Vec<Vec<usize>>,
}

impl ShelvedLoop {
    pub fn write(slate: &SlateLoop, folder: &Path) -> Result<Self> {
        let mut file = BufWriter::new(open_unlisted(folder)?);
        let mut intervals = Vec::with_capacity(slate.intervals.len());
        for interval in &slate.intervals {
            let samples = || interval.keyframes.iter().chain(&interval.deltas);
            samples().try_for_each(|sample| file.write_all(sample))?;
            intervals.push(samples().map(Vec::len).collect());
        }
        Ok(Self {
            file: Mutex::new(file.into_inner().map_err(|e| e.into_error())?),
            shape: slate.shape,
            intervals,
        })
    }

    /// Empty the file, as a disk that lost it would.
    #[cfg(test)]
    pub fn lose(&self) {
        self.file.lock().set_len(0).unwrap();
    }

    pub fn read(&self) -> Result<SlateLoop> {
        let mut file = self.file.lock();
        file.rewind()?;
        let mut file = BufReader::new(&mut *file);
        let mut sample = |&size: &usize| {
            let mut bytes = vec![0; size];
            file.read_exact(&mut bytes).map(|()| bytes)
        };
        let intervals = self
            .intervals
            .iter()
            .map(|sizes| {
                Ok(Interval {
                    keyframes: [sample(&sizes[0])?, sample(&sizes[1])?],
                    deltas: sizes[2..].iter().map(&mut sample).collect::<Result<_>>()?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(SlateLoop {
            intervals,
            shape: self.shape,
        })
    }
}

/// A new file in `folder` that the system deletes once it is closed, a
/// crash included.
fn open_unlisted(folder: &Path) -> Result<File> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let path = folder.join(format!(
        "instantclone-screen-{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem as fs;
        // Temporary: Windows writes it to the disk only when it needs the
        // memory it caches the file in.
        options
            .custom_flags(fs::FILE_FLAG_DELETE_ON_CLOSE)
            .attributes(fs::FILE_ATTRIBUTE_TEMPORARY);
    }
    let file = options.open(&path)?;
    #[cfg(unix)]
    std::fs::remove_file(&path)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slate() -> SlateLoop {
        let interval = |first: u8| Interval {
            keyframes: [vec![first; 700], vec![first + 1; 700]],
            deltas: vec![vec![first + 2; 3], Vec::new(), vec![first + 3; 90_000]],
        };
        SlateLoop {
            intervals: vec![interval(0), interval(10)],
            shape: StreamShape {
                width: 1920,
                height: 1080,
                fps: 60,
            },
        }
    }

    /// Whatever goes in comes back the same, as often as it is asked for,
    /// and the file is gone with it.
    #[test]
    fn a_shelved_loop_reads_back_whole_and_leaves_no_file() {
        let folder = crate::test_support::TestDir::new("ic-shelf");
        let kept = slate();
        let shelved = ShelvedLoop::write(&kept, folder.path()).unwrap();
        for _ in 0..2 {
            let read = shelved.read().unwrap();
            assert_eq!(read.shape, kept.shape);
            assert_eq!(read.intervals.len(), kept.intervals.len());
            for (read, kept) in read.intervals.iter().zip(&kept.intervals) {
                assert!(read.keyframes == kept.keyframes && read.deltas == kept.deltas);
            }
        }
        drop(shelved);
        let left = std::fs::read_dir(folder.path()).unwrap().count();
        assert_eq!(left, 0, "no file left behind");
    }

    #[test]
    fn a_folder_that_takes_no_files_is_an_error() {
        let folder = crate::test_support::TestDir::new("ic-shelf-none");
        assert!(ShelvedLoop::write(&slate(), &folder.join("missing")).is_err());
    }
}
