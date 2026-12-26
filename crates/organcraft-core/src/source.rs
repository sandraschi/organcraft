//! Where an organ's files come from: a folder with a `.organ` file beside its samples, or a
//! GrandOrgue organ package (`.orgue`, a zip archive holding one or more `.organ` files and
//! their samples, usually WavPack-compressed).
//!
//! An organ inside a package is named `C:\path\Set.orgue::Organ.organ`. A bare package path
//! means the first organ listed in the package's index.

use crate::CoreError;
use organcraft_odf::odf::{self, Ini, OrganDef};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

const MEMBER_SEPARATOR: &str = "::";
/// Largest file read out of a package. A sample is far smaller; a zip can claim any size.
const MAX_MEMBER_BYTES: u64 = 1 << 30;

/// One organ offered by a package.
#[derive(Debug, Clone, Serialize)]
pub struct PackageOrgan {
    /// The spec to pass to `organ.load`.
    pub path: PathBuf,
    pub filename: String,
    pub church_name: String,
    pub builder: String,
    pub stops: usize,
}

/// Split `Set.orgue::Organ.organ` into the package path and the member name. Only a package has
/// members: anything else is one path.
pub(crate) fn split_spec(spec: &Path) -> (PathBuf, Option<String>) {
    let text = spec.to_string_lossy();
    match text.split_once(MEMBER_SEPARATOR) {
        Some((package, member)) if !member.is_empty() && is_package(Path::new(package)) => {
            (PathBuf::from(package), Some(member.to_string()))
        }
        _ => (spec.to_owned(), None),
    }
}

/// A file name from an organ definition as it is joined to the organ's folder.
pub(crate) fn relative(name: &str) -> String {
    name.replace('\\', "/").trim_start_matches("./").to_owned()
}

pub(crate) fn is_package(path: &Path) -> bool {
    path.extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("orgue"))
}

/// True when the folder file or the package named by `spec` exists.
pub fn exists(spec: &Path) -> bool {
    split_spec(spec).0.is_file()
}

fn zip_error(e: impl std::fmt::Display) -> CoreError {
    CoreError::Unsupported(format!("organ package: {e}"))
}

fn key(name: &str) -> String {
    relative(name).to_ascii_lowercase()
}

struct Package {
    archive: zip::ZipArchive<File>,
    /// Lower-cased, forward-slashed entry name to its index in the archive.
    index: HashMap<String, usize>,
    /// Every file entry with its own spelling and uncompressed size.
    files: Vec<(String, u64)>,
}

impl Package {
    fn open(path: &Path) -> Result<Self, CoreError> {
        let mut archive = zip::ZipArchive::new(File::open(path)?).map_err(zip_error)?;
        let mut index = HashMap::with_capacity(archive.len());
        let mut files = Vec::with_capacity(archive.len());
        for i in 0..archive.len() {
            let entry = archive.by_index(i).map_err(zip_error)?;
            let name = entry.name().map_err(zip_error)?;
            if !entry.is_dir() {
                files.push((name.replace('\\', "/"), entry.size()));
            }
            index.insert(key(&name), i);
        }
        Ok(Self {
            archive,
            index,
            files,
        })
    }

    fn read(&mut self, name: &str) -> Result<Vec<u8>, CoreError> {
        let i = *self.index.get(&key(name)).ok_or_else(|| {
            CoreError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("{name} is not in the package"),
            ))
        })?;
        let entry = self.archive.by_index(i).map_err(zip_error)?;
        let too_large = || zip_error(format!("{name} is too large"));
        if entry.size() > MAX_MEMBER_BYTES {
            return Err(too_large());
        }
        // The size is a claim: reserve little on its word and stop at the limit.
        let mut bytes = Vec::with_capacity(entry.size().min(1 << 24) as usize);
        entry.take(MAX_MEMBER_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_MEMBER_BYTES {
            return Err(too_large());
        }
        Ok(bytes)
    }

    /// (filename, church name, builder) per organ, from `organindex.ini`, else every `.organ`.
    fn organs(&mut self) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        if let Ok(bytes) = self.read("organindex.ini") {
            let ini = Ini::parse(&odf::decode(&bytes));
            for n in 1..=999 {
                let section = format!("Organ{n:03}");
                let Some(filename) = ini.get(&section, "Filename") else {
                    break;
                };
                out.push((
                    filename.to_string(),
                    ini.get(&section, "ChurchName").unwrap_or("").to_string(),
                    ini.get(&section, "OrganBuilder").unwrap_or("").to_string(),
                ));
            }
        }
        if out.is_empty() {
            let mut names: Vec<&String> = self
                .index
                .keys()
                .filter(|k| k.ends_with(".organ") && !k.contains('/'))
                .collect();
            names.sort();
            out = names
                .into_iter()
                .map(|n| (n.clone(), String::new(), String::new()))
                .collect();
        }
        out
    }
}

/// The organs a package offers, each with the spec that loads it.
pub fn package_organs(package: &Path) -> Result<Vec<PackageOrgan>, CoreError> {
    let mut pkg = Package::open(package)?;
    let mut out = Vec::new();
    for (filename, church_name, builder) in pkg.organs() {
        let stops = pkg
            .read(&filename)
            .ok()
            .and_then(|b| odf::parse_odf_text(&odf::decode(&b)).ok())
            .map_or(0, |d| d.stop_count());
        out.push(PackageOrgan {
            path: PathBuf::from(format!("{}{MEMBER_SEPARATOR}{filename}", package.display())),
            filename,
            church_name,
            builder,
            stops,
        });
    }
    Ok(out)
}

/// An opened organ: its definition text and a way to read its sample files.
pub struct OrganSource {
    files: Files,
    definition: String,
}

enum Files {
    Folder(PathBuf),
    Package(Box<Package>),
}

impl OrganSource {
    pub fn open(spec: &Path) -> Result<Self, CoreError> {
        let (path, member) = split_spec(spec);
        if !is_package(&path) {
            let definition = odf::decode(&std::fs::read(&path)?);
            let base = path.parent().unwrap_or(Path::new(".")).to_owned();
            return Ok(Self {
                files: Files::Folder(base),
                definition,
            });
        }
        let mut pkg = Package::open(&path)?;
        let member = match member {
            Some(m) => m,
            None => pkg
                .organs()
                .into_iter()
                .next()
                .map(|o| o.0)
                .ok_or_else(|| zip_error("the package holds no .organ file"))?,
        };
        let definition = odf::decode(&pkg.read(&member)?);
        Ok(Self {
            files: Files::Package(Box::new(pkg)),
            definition,
        })
    }

    pub fn definition(&self) -> Result<OrganDef, CoreError> {
        Ok(odf::parse_odf_text(&self.definition)?)
    }

    /// The definition as text (decoded from its own character set).
    pub fn definition_text(&self) -> &str {
        &self.definition
    }

    /// Files beside the definition whose names end with one of `extensions` (lower case,
    /// with the dot), relative and forward-slashed, with their sizes. A folder is searched
    /// breadth first, three levels (the folder and two below) and at most 20 000 entries, so
    /// a sample tree is not walked in full and the shallow info folders come first.
    pub fn files_with(&self, extensions: &[&str]) -> Vec<(String, u64)> {
        let wanted = |name: &str| {
            let lower = name.to_ascii_lowercase();
            extensions.iter().any(|x| lower.ends_with(x))
        };
        match &self.files {
            Files::Package(pkg) => pkg
                .files
                .iter()
                .filter(|(n, _)| wanted(n))
                .cloned()
                .collect(),
            Files::Folder(base) => {
                let mut out = Vec::new();
                let mut seen = 0usize;
                let mut queue = std::collections::VecDeque::from([(base.clone(), 0usize)]);
                while let Some((dir, depth)) = queue.pop_front() {
                    let Ok(rd) = std::fs::read_dir(&dir) else {
                        continue;
                    };
                    for e in rd.flatten() {
                        seen += 1;
                        if seen > 20_000 {
                            return out;
                        }
                        let p = e.path();
                        match e.file_type() {
                            Ok(t) if t.is_dir() && depth < 2 => queue.push_back((p, depth + 1)),
                            Ok(t) if t.is_file() => {
                                let rel = p
                                    .strip_prefix(base)
                                    .unwrap_or(&p)
                                    .to_string_lossy()
                                    .replace('\\', "/");
                                if wanted(&rel) {
                                    let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                                    out.push((rel, size));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                out
            }
        }
    }

    /// Bytes of one file named relative to the definition (either slash direction).
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, CoreError> {
        match &mut self.files {
            Files::Folder(base) => Ok(std::fs::read(base.join(relative(name)))?),
            Files::Package(pkg) => pkg.read(name),
        }
    }
}

/// Turn a WavPack stream back into the WAV file it was made from, including the original
/// header and trailer chunks (loop and cue points live there).
pub fn wavpack_to_wav(stream: &[u8]) -> Result<Vec<u8>, CoreError> {
    use wavicle::format::meta;
    let wv = |e: wavicle::Error| CoreError::Unsupported(format!("WavPack: {e}"));
    let (mut header, mut trailer) = (Vec::new(), Vec::new());
    for block in wavicle::Blocks::new(stream) {
        for sub in block.map_err(wv)?.sub_blocks() {
            let sub = sub.map_err(wv)?;
            if sub.id == meta::RIFF_HEADER && header.is_empty() {
                header = sub.data.to_vec();
            } else if sub.id == meta::RIFF_TRAILER {
                trailer.extend_from_slice(sub.data);
            }
        }
    }
    let decoded = wavicle::decode_stream(stream).map_err(wv)?;
    let bytes_per_sample = (decoded.bits_per_sample / 8) as usize;
    let mut pcm = Vec::with_capacity(decoded.samples.len() * bytes_per_sample);
    for s in &decoded.samples {
        pcm.extend_from_slice(&s.to_le_bytes()[..bytes_per_sample.min(4)]);
    }
    if header.is_empty() {
        // No stored header: write a minimal one so the sample still plays (without loops).
        let channels = decoded.channels as u16;
        let block_align = channels * bytes_per_sample as u16;
        header.extend_from_slice(b"RIFF");
        header.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        header.extend_from_slice(b"WAVEfmt ");
        header.extend_from_slice(&16u32.to_le_bytes());
        header.extend_from_slice(&(if decoded.is_float { 3u16 } else { 1u16 }).to_le_bytes());
        header.extend_from_slice(&channels.to_le_bytes());
        header.extend_from_slice(&decoded.sample_rate.to_le_bytes());
        header.extend_from_slice(&(decoded.sample_rate * u32::from(block_align)).to_le_bytes());
        header.extend_from_slice(&block_align.to_le_bytes());
        header.extend_from_slice(&(decoded.bits_per_sample as u16).to_le_bytes());
        header.extend_from_slice(b"data");
        header.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    }
    let mut wav = header;
    wav.extend_from_slice(&pcm);
    wav.extend_from_slice(&trailer);
    Ok(wav)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn specs_split_into_package_and_member() {
        let (p, m) = split_spec(Path::new(r"C:\sets\Pitea.orgue::PiteaExtended.organ"));
        assert_eq!(p, Path::new(r"C:\sets\Pitea.orgue"));
        assert_eq!(m.as_deref(), Some("PiteaExtended.organ"));
        let (p, m) = split_spec(Path::new(r"C:\sets\burea.organ"));
        assert_eq!((p.as_path(), m), (Path::new(r"C:\sets\burea.organ"), None));
        assert!(is_package(Path::new("x.ORGUE")));
        assert!(!is_package(Path::new("x.organ")));
    }

    #[test]
    fn a_package_lists_its_organs_and_serves_files_by_any_slash_or_case() {
        let dir = std::env::temp_dir().join(format!("organcraft-pkg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Tiny.orgue");
        let odf_text = "[Organ]\nChurchName=Tiny\nNumberOfManuals=1\nHasPedals=N\n\
            [Manual001]\nName=Great\nNumberOfLogicalKeys=2\nFirstAccessibleKeyLogicalKeyNumber=1\n\
            FirstAccessibleKeyMIDINoteNumber=60\nNumberOfAccessibleKeys=2\nNumberOfStops=1\nStop001=001\n\
            [Stop001]\nName=Flute 8\nNumberOfLogicalPipes=2\nFirstAccessiblePipeLogicalKeyNumber=1\n\
            NumberOfAccessiblePipes=2\nPipe001=Flute\\060-C.wav\nPipe002=Flute\\061-C#.wav\n";
        {
            let mut z = zip::ZipWriter::new(File::create(&path).unwrap());
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            z.start_file("organindex.ini", opts).unwrap();
            z.write_all(b"[General]\nOrganCount=1\n[Organ001]\nFilename=Tiny.organ\nChurchName=Tiny Chapel\nOrganBuilder=Nobody\n").unwrap();
            z.start_file("Tiny.organ", opts).unwrap();
            z.write_all(odf_text.as_bytes()).unwrap();
            z.start_file("Flute/060-C.wav", opts).unwrap();
            z.write_all(b"not really audio").unwrap();
            z.finish().unwrap();
        }
        let organs = package_organs(&path).unwrap();
        assert_eq!(organs.len(), 1);
        assert_eq!(
            (organs[0].church_name.as_str(), organs[0].stops),
            ("Tiny Chapel", 1)
        );
        assert!(organs[0]
            .path
            .to_string_lossy()
            .ends_with("Tiny.orgue::Tiny.organ"));
        assert!(exists(&organs[0].path));
        // A bare package path opens its first organ.
        let mut src = OrganSource::open(&path).unwrap();
        assert_eq!(src.definition().unwrap().stop_count(), 1);
        assert_eq!(src.read("FLUTE\\060-C.wav").unwrap(), b"not really audio");
        assert!(src.read("Flute\\061-C#.wav").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A zip of one entry whose directory claims `size` bytes for four bytes of data.
    fn boastful_zip(size: u64) -> Vec<u8> {
        let name = b"A.organ";
        let mut z = b"PK\x03\x04".to_vec();
        z.extend([20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        z.extend([0u8; 4]);
        z.extend([4, 0, 0, 0, 4, 0, 0, 0, name.len() as u8, 0, 0, 0]);
        z.extend(name);
        z.extend(b"[A]\n");
        let start = z.len() as u32;
        z.extend(b"PK\x01\x02");
        z.extend([45, 0, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        z.extend([0u8; 4]);
        z.extend([
            4,
            0,
            0,
            0,
            0xFF,
            0xFF,
            0xFF,
            0xFF,
            name.len() as u8,
            0,
            12,
            0,
        ]);
        z.extend([0u8; 14]);
        z.extend(name);
        z.extend([1, 0, 8, 0]);
        z.extend(size.to_le_bytes());
        let len = z.len() as u32 - start;
        z.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
        z.extend(len.to_le_bytes());
        z.extend(start.to_le_bytes());
        z.extend([0, 0]);
        z
    }

    /// Reserving what the directory claims ended the whole program.
    #[test]
    fn a_package_that_claims_an_impossible_size_is_no_crash() {
        let path =
            std::env::temp_dir().join(format!("organcraft-boast-{}.orgue", std::process::id()));
        std::fs::write(&path, boastful_zip(1 << 45)).unwrap();
        let mut pkg = Package::open(&path).unwrap();
        assert_eq!(pkg.files, [("A.organ".to_owned(), 1 << 45)]);
        assert!(pkg.read("A.organ").is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn wavpack_round_trips_to_a_wav_the_loader_reads() {
        // Encode two stereo 16-bit frames, then recover a WAV with a synthesised header.
        let params = wavicle::EncodeParams {
            channels: 2,
            sample_rate: 44_100,
            bits_per_sample: 16,
        };
        let samples = [1000, -1000, 16_000, -16_000];
        let wv = wavicle::encode_int(params, &samples).unwrap();
        let wav = wavpack_to_wav(&wv).unwrap();
        let (data, meta) = crate::engine::decode_wav(&wav).unwrap();
        assert_eq!(meta.format.unwrap().sample_rate, 44_100);
        assert_eq!(data.pcm.len(), 4);
        assert_eq!(data.pcm[2], 16_000);
    }
}
