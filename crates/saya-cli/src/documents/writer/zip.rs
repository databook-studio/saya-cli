//! The container a new file is written in: each part packed, and the list of
//! them at the end.

use std::io::Write as _;

use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

/// The first day the format can name. A file says nothing of when it was made.
const DAY: u16 = 0x0021;

#[derive(Default)]
pub(super) struct Container {
    out: Vec<u8>,
    listed: Vec<u8>,
    count: u16,
}

impl Container {
    /// Adds a part. `None` when it is larger than the format can say, which no
    /// content a call can carry comes to.
    pub(super) fn add(&mut self, name: &str, data: &[u8]) -> Option<()> {
        let mut deflate = DeflateEncoder::new(Vec::new(), Compression::default());
        deflate.write_all(data).ok()?;
        let packed = deflate.finish().ok()?;
        let mut sum = Crc::new();
        sum.update(data);
        let at = u32::try_from(self.out.len()).ok()?;
        let mut facts = Vec::new();
        for number in [20u16, 0x0800, 8, 0, DAY] {
            facts.extend(number.to_le_bytes());
        }
        for number in [
            sum.sum(),
            u32::try_from(packed.len()).ok()?,
            u32::try_from(data.len()).ok()?,
        ] {
            facts.extend(number.to_le_bytes());
        }
        facts.extend(u16::try_from(name.len()).ok()?.to_le_bytes());
        facts.extend([0, 0]);

        self.out.extend(b"PK\x03\x04");
        self.out.extend(&facts);
        self.out.extend(name.as_bytes());
        self.out.extend(packed);

        self.listed.extend(b"PK\x01\x02\x14\0");
        self.listed.extend(&facts);
        self.listed.extend([0; 10]);
        self.listed.extend(at.to_le_bytes());
        self.listed.extend(name.as_bytes());
        self.count = self.count.checked_add(1)?;
        Some(())
    }

    pub(super) fn finish(mut self) -> Option<Vec<u8>> {
        let start = u32::try_from(self.out.len()).ok()?;
        let size = u32::try_from(self.listed.len()).ok()?;
        self.out.append(&mut self.listed);
        self.out.extend(b"PK\x05\x06\0\0\0\0");
        self.out.extend(self.count.to_le_bytes());
        self.out.extend(self.count.to_le_bytes());
        self.out.extend(size.to_le_bytes());
        self.out.extend(start.to_le_bytes());
        self.out.extend([0, 0]);
        Some(self.out)
    }
}
