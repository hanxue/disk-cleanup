//! Sector-aligned buffered reader over a raw Windows volume handle.
//!
//! Raw volume handles (`\\.\C:`, `\\.\D:`) reject any read whose byte offset or
//! length is not aligned to the volume's sector size — Windows returns
//! `ERROR_INVALID_PARAMETER` (os error 87). The `ntfs` crate reads through binrw,
//! which issues byte-level `read_exact` calls at arbitrary offsets, and
//! `std::io::BufReader` does not guarantee that its underlying fills stay aligned.
//! The result is a spurious os-error-87 partway through parsing the boot sector.
//!
//! [`AlignedVolumeReader`] fixes this: every underlying read is a large,
//! sector-aligned block issued with `seek_read` (offset AND length aligned), and
//! arbitrary `Read`/`Seek` requests are served from an in-memory block cache.
//! To the `ntfs` crate it looks like an ordinary byte-addressable reader.
//!
//! Safety contract (ADR-0004): READ-ONLY. This adapter only ever reads.

use std::io::{self, Read, Seek, SeekFrom};

/// Alignment (bytes) for every underlying volume read. 4096 covers both classic
/// 512-byte sectors and 4Kn Advanced-Format volumes: it is a multiple of every
/// sector size Windows supports (512/1024/2048/4096), so a 4096-aligned read is
/// also aligned to the real sector size.
pub const ALIGN: u64 = 4096;

/// Size of each aligned block pulled from the volume in one `read_at` call.
/// A multiple of [`ALIGN`]; large enough to amortise the many small reads the
/// `ntfs` crate makes (MFT records are 1 KiB each, read sequentially).
const BLOCK: usize = 4 * 1024 * 1024; // 4 MiB

/// Offset-based read primitive. Implemented for [`std::fs::File`] via `seek_read`;
/// abstracted so the alignment contract can be unit-tested without a real volume.
pub trait ReadAt {
    /// Read into `buf` starting at absolute byte `offset`. Returns bytes read.
    /// Implementations MUST reject (with os error 87) any call whose `offset` or
    /// `buf.len()` is not a multiple of [`ALIGN`] — this mirrors the raw-volume rule.
    fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize>;
    /// Total readable size in bytes.
    fn size(&self) -> u64;
}

/// A `Read + Seek` view over a [`ReadAt`] source that guarantees every underlying
/// read is sector-aligned. See the module docs for why this exists.
pub struct AlignedVolumeReader<R: ReadAt> {
    inner: R,
    /// Readable size, rounded DOWN to a multiple of [`ALIGN`] so no read ever
    /// straddles the (possibly unaligned) end of the volume. NTFS metadata and
    /// file data never live in the final sub-4096-byte sliver.
    size: u64,
    pos: u64,
    buf: Vec<u8>,
    /// Absolute file offset of `buf[0]`; `u64::MAX` when the cache is empty.
    buf_start: u64,
    /// Number of valid bytes currently in `buf`.
    buf_len: usize,
}

impl<R: ReadAt> AlignedVolumeReader<R> {
    /// Derives the readable size from `inner.size()`. Correct for regular files
    /// and in-memory images. NOT for raw volume handles: a volume handle's
    /// `File::metadata().len()` is 0 (GetFileSizeEx is meaningless on `\\.\C:`),
    /// which makes every read return EOF. For volumes use [`Self::with_size`] /
    /// [`for_volume`] and pass the real size from `GetDiskFreeSpaceExW`.
    pub fn new(inner: R) -> Self {
        let raw = inner.size();
        Self::with_size(inner, raw)
    }

    /// Build a reader with an explicit readable `size` (floored to [`ALIGN`]).
    /// Use this for raw volume handles, whose size cannot be queried via metadata.
    pub fn with_size(inner: R, size: u64) -> Self {
        let size = size - (size % ALIGN);
        Self {
            inner,
            size,
            pos: 0,
            buf: vec![0u8; BLOCK],
            buf_start: u64::MAX,
            buf_len: 0,
        }
    }

    /// Load the aligned block containing `self.pos` into the cache.
    fn fill(&mut self) -> io::Result<()> {
        let aligned = self.pos - (self.pos % ALIGN);
        // Clamp the block so it never exceeds the (aligned-down) volume size.
        let remaining = self.size.saturating_sub(aligned);
        let len = (BLOCK as u64).min(remaining) as usize;
        // `remaining` is a multiple of ALIGN (both size and aligned are), so `len`
        // is too, except possibly the final partial block which we floor to ALIGN.
        let len = len - (len % ALIGN as usize);
        if len == 0 {
            self.buf_start = aligned;
            self.buf_len = 0;
            return Ok(());
        }
        let got = self.inner.read_at(&mut self.buf[..len], aligned)?;
        self.buf_start = aligned;
        self.buf_len = got;
        Ok(())
    }

    fn cached(&self) -> bool {
        self.buf_len > 0 && self.pos >= self.buf_start && self.pos < self.buf_start + self.buf_len as u64
    }
}

impl<R: ReadAt> Read for AlignedVolumeReader<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.pos >= self.size {
            return Ok(0);
        }
        if !self.cached() {
            self.fill()?;
        }
        if self.buf_len == 0 || self.pos < self.buf_start {
            return Ok(0);
        }
        let off = (self.pos - self.buf_start) as usize;
        let avail = self.buf_len - off;
        if avail == 0 {
            return Ok(0);
        }
        let n = avail.min(out.len());
        out[..n].copy_from_slice(&self.buf[off..off + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl<R: ReadAt> Seek for AlignedVolumeReader<R> {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let target: i128 = match from {
            SeekFrom::Start(n) => n as i128,
            SeekFrom::End(n) => self.size as i128 + n as i128,
            SeekFrom::Current(n) => self.pos as i128 + n as i128,
        };
        if target < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "cannot seek to a negative position",
            ));
        }
        self.pos = target as u64;
        Ok(self.pos)
    }
}

// --- File adapter (Windows) -------------------------------------------------

#[cfg(windows)]
impl ReadAt for std::fs::File {
    fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
        use std::os::windows::fs::FileExt;
        self.seek_read(buf, offset)
    }
    fn size(&self) -> u64 {
        self.metadata().map(|m| m.len()).unwrap_or(0)
    }
}

/// Convenience constructor for a raw volume `File`. `size` MUST be the real volume
/// size (e.g. `volumes::volume_total_bytes`, backed by GetDiskFreeSpaceExW) — a
/// volume handle's `metadata().len()` is 0 and would make every read return EOF.
#[cfg(windows)]
pub fn for_volume(file: std::fs::File, size: u64) -> AlignedVolumeReader<std::fs::File> {
    AlignedVolumeReader::with_size(file, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake volume that ENFORCES the raw-volume alignment rule: any read whose
    /// offset or length is not a multiple of ALIGN fails with os error 87, exactly
    /// like `\\.\D:`. If the adapter ever issues an unaligned read, tests fail.
    struct StrictVolume {
        data: Vec<u8>,
    }

    impl ReadAt for StrictVolume {
        fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
            if offset % ALIGN != 0 || (buf.len() as u64) % ALIGN != 0 {
                return Err(io::Error::from_raw_os_error(87)); // ERROR_INVALID_PARAMETER
            }
            let start = offset as usize;
            if start >= self.data.len() {
                return Ok(0);
            }
            let end = (start + buf.len()).min(self.data.len());
            let n = end - start;
            buf[..n].copy_from_slice(&self.data[start..end]);
            Ok(n)
        }
        fn size(&self) -> u64 {
            self.data.len() as u64
        }
    }

    fn fixture(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn sequential_read_matches_source() {
        let data = fixture(10 * 1024 * 1024 + 4096); // >2 blocks, aligned size
        let mut r = AlignedVolumeReader::new(StrictVolume { data: data.clone() });
        let mut got = Vec::new();
        r.read_to_end(&mut got).unwrap();
        // Reader floors size to ALIGN; fixture is already a multiple of ALIGN.
        assert_eq!(got, data);
    }

    #[test]
    fn byte_by_byte_never_misaligns() {
        // Reading one byte at a time forces many small reads; the adapter must
        // still only touch the StrictVolume at aligned offsets/lengths.
        let data = fixture(3 * 4096);
        let mut r = AlignedVolumeReader::new(StrictVolume { data: data.clone() });
        let mut got = Vec::new();
        let mut one = [0u8; 1];
        while r.read(&mut one).unwrap() == 1 {
            got.push(one[0]);
        }
        assert_eq!(got, data);
    }

    #[test]
    fn random_seeks_read_correct_bytes() {
        let data = fixture(6 * 4096);
        let mut r = AlignedVolumeReader::new(StrictVolume { data: data.clone() });
        // Read across the boot-sector boundary region that broke in production.
        for off in [0u64, 3, 11, 511, 512, 4095, 4096, 8191, 12288] {
            r.seek(SeekFrom::Start(off)).unwrap();
            let mut b = [0u8; 5];
            let n = r.read(&mut b).unwrap();
            assert_eq!(&b[..n], &data[off as usize..off as usize + n], "off={off}");
        }
    }

    #[test]
    fn tail_smaller_than_align_is_unreadable_but_safe() {
        // Volume size not a multiple of ALIGN: last sliver is floored away, no panic.
        let data = fixture(4096 + 100);
        let mut r = AlignedVolumeReader::new(StrictVolume { data: data.clone() });
        let mut got = Vec::new();
        r.read_to_end(&mut got).unwrap();
        assert_eq!(got.len(), 4096);
        assert_eq!(got, &data[..4096]);
    }

    /// A source whose `size()` lies (returns 0) but whose `read_at` works — models
    /// a raw volume handle, where `File::metadata().len()` is 0. Guards the
    /// `for_volume`/`with_size` fix: `new()` would EOF immediately, `with_size` works.
    struct ZeroSizeVolume {
        data: Vec<u8>,
    }
    impl ReadAt for ZeroSizeVolume {
        fn read_at(&self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
            if offset % ALIGN != 0 || (buf.len() as u64) % ALIGN != 0 {
                return Err(io::Error::from_raw_os_error(87));
            }
            let start = offset as usize;
            if start >= self.data.len() {
                return Ok(0);
            }
            let end = (start + buf.len()).min(self.data.len());
            let n = end - start;
            buf[..n].copy_from_slice(&self.data[start..end]);
            Ok(n)
        }
        fn size(&self) -> u64 {
            0 // the bug: volume handles report 0 length via metadata
        }
    }

    #[test]
    fn explicit_size_reads_when_inner_size_is_zero() {
        let data = fixture(8 * 4096);
        let len = data.len() as u64;
        // new() trusts inner.size()==0 -> immediate EOF (the production bug).
        let mut a = AlignedVolumeReader::new(ZeroSizeVolume { data: data.clone() });
        let mut got = Vec::new();
        a.read_to_end(&mut got).unwrap();
        assert!(got.is_empty(), "new() on a zero-size source must read nothing");
        // with_size() given the real size -> reads correctly.
        let mut b = AlignedVolumeReader::with_size(ZeroSizeVolume { data: data.clone() }, len);
        let mut got2 = Vec::new();
        b.read_to_end(&mut got2).unwrap();
        assert_eq!(got2, data);
    }
}
