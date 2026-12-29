use super::*;
use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Component, Prefix},
};
use windows_sys::Win32::System::{Ioctl::*, IO::DeviceIoControl};
pub(super) struct Volume {
    dev: File,
    volume: u64,
    root: u64,
}
impl Volume {
    pub(super) fn open(root: &Path) -> R<Self> {
        let Some(Component::Prefix(p)) = root.components().next() else {
            return Err("drive".into());
        };
        let (Prefix::VerbatimDisk(letter) | Prefix::Disk(letter)) = p.kind() else {
            return Err("local drive".into());
        };
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(0x02000000)
            .open(root)?;
        let info = winapi_util::file::information(&f)?;
        let dev = OpenOptions::new()
            .read(true)
            .share_mode(7)
            .open(format!(r"\\.\{}:", letter as char))?;
        Ok(Self {
            dev,
            volume: info.volume_serial_number(),
            root: info.file_index(),
        })
    }
    fn call<T>(&self, code: u32, input: Option<&T>, out: &mut [u64]) -> io::Result<usize> {
        let (ptr, len) = input.map_or((std::ptr::null(), 0), |v| {
            (
                std::ptr::from_ref(v).cast(),
                std::mem::size_of::<T>() as u32,
            )
        });
        let mut n = 0;
        // Synchronous call on a live volume handle. Input and aligned output live through return.
        let ok = unsafe {
            DeviceIoControl(
                self.dev.as_raw_handle(),
                code,
                ptr,
                len,
                out.as_mut_ptr().cast(),
                std::mem::size_of_val(out) as u32,
                &mut n,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if n < 8 || n as usize > std::mem::size_of_val(out) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(n as usize)
    }
    fn pages(&self, mut pos: u64, end: Option<(u64, u64)>) -> R<Vec<Item>> {
        let mut buf = vec![0u64; 8192];
        let mut rows = vec![];
        for _ in 0..128 {
            let n = if let Some((target, id)) = end {
                if pos >= target {
                    return Ok(rows);
                }
                self.call(
                    FSCTL_READ_USN_JOURNAL,
                    Some(&READ_USN_JOURNAL_DATA_V0 {
                        StartUsn: pos.try_into()?,
                        ReasonMask: u32::MAX,
                        UsnJournalID: id,
                        ..Default::default()
                    }),
                    &mut buf,
                )?
            } else {
                match self.call(
                    FSCTL_ENUM_USN_DATA,
                    Some(&MFT_ENUM_DATA_V0 {
                        StartFileReferenceNumber: pos,
                        LowUsn: 0,
                        HighUsn: i64::MAX,
                    }),
                    &mut buf,
                ) {
                    Ok(n) => n,
                    Err(e) if e.raw_os_error() == Some(38) => return Ok(rows),
                    Err(e) => return Err(e.into()),
                }
            };
            if buf[0] <= pos {
                return Err("cursor stalled".into());
            }
            pos = buf[0];
            // Only bytes initialized by DeviceIoControl are exposed, after the continuation word.
            let bytes =
                unsafe { std::slice::from_raw_parts(buf[1..].as_ptr().cast::<u8>(), n - 8) };
            decode(bytes, &mut rows, if end.is_some() { 8192 } else { 65536 })?;
        }
        Err("page cap".into())
    }
}
impl Feed for Volume {
    fn head(&self) -> R<Head> {
        let mut data = [0u64; 16];
        if self.call::<()>(FSCTL_QUERY_USN_JOURNAL, None, &mut data)? < 56 {
            return Err("short head".into());
        }
        Ok(Head {
            volume: self.volume,
            root: self.root,
            journal: data[0],
            first: data[1].max(data[3]),
            next: data[2],
        })
    }
    fn snapshot(&self) -> R<Vec<Item>> {
        self.pages(0, None)
    }
    fn changes(&self, from: u64, to: u64, id: u64) -> R<Vec<Item>> {
        self.pages(from, Some((to, id)))
    }
    fn directory(&self, p: &Path) -> R<u64> {
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(0x02000000)
            .open(p)?;
        let i = winapi_util::file::information(&f)?;
        if i.volume_serial_number() != self.volume {
            return Err("volume mismatch".into());
        }
        Ok(i.file_index())
    }
}
