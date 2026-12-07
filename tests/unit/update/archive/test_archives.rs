use flate2::Compression;
use flate2::write::GzEncoder;

/// One entry of a hand-built test archive.
pub struct Entry<'a> {
    pub name: &'a str,
    pub kind: u8,
    pub data: &'a [u8],
    pub link: &'a str,
}

/// Builds a tar.gz writing the raw header name, so names tar refuses to create (`..`,
/// absolute) can be tested.
pub fn build(entries: &[Entry]) -> Vec<u8> {
    let mut tar = Vec::new();
    for entry in entries {
        let mut header = tar::Header::new_ustar();
        let name = entry.name.as_bytes();
        header.as_old_mut().name[..name.len()].copy_from_slice(name);
        let link = entry.link.as_bytes();
        header.as_old_mut().linkname[..link.len()].copy_from_slice(link);
        header.set_size(entry.data.len() as u64);
        header.set_mode(0o755);
        header.set_entry_type(tar::EntryType::new(entry.kind));
        header.set_cksum();
        tar.extend_from_slice(header.as_bytes());
        tar.extend_from_slice(entry.data);
        let pad = (512 - entry.data.len() % 512) % 512;
        tar.extend(std::iter::repeat_n(0u8, pad));
    }
    tar.extend(std::iter::repeat_n(0u8, 1024));
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    std::io::Write::write_all(&mut gz, &tar).unwrap();
    gz.finish().unwrap()
}

pub fn single(name: &str, data: &[u8]) -> Vec<u8> {
    build(&[Entry {
        name,
        kind: b'0',
        data,
        link: "",
    }])
}
