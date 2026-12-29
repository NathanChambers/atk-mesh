//! Schema 5 keeps the base generation immutable. Only mesh.toml publishes a log root.
use super::*;
use std::io::{Read, Seek, SeekFrom, Write};

pub(super) mod connectivity;
pub(super) mod rotation;
use connectivity::Connectivity;
use rotation::Log;

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Root {
    Indexed {
        connectivity: Connectivity,
        coordinates: Option<Block>,
    },
    Coordinates(Block),
}

impl Root {
    fn coordinates(&self) -> Option<&Block> {
        match self {
            Self::Coordinates(block) => Some(block),
            Self::Indexed { coordinates, .. } => coordinates.as_ref(),
        }
    }
}

pub(super) const LOG: &str = "positions.log";
type Positions = BTreeMap<u64, [f64; 3]>;
type Index = BTreeMap<u8, Block>;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Block {
    offset: u64,
    length: u32,
    #[serde(with = "digest_hex")]
    digest: [u8; 32],
}

const MAX_BLOCK: u32 = 4 * 1024 * 1024;

trait Page: Sized {
    fn encode(&self) -> Result<Vec<u8>>;
    fn decode(bytes: &[u8]) -> Result<Self>;
}

mod digest_hex {
    use super::*;
    use serde::{Deserializer, Serializer, de::Error};

    pub(super) fn serialize<S: Serializer>(
        digest: &[u8; 32],
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        let value = sha2::digest::Output::<Sha256>::from(*digest);
        serializer.serialize_str(&format!("{value:x}"))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<[u8; 32], D::Error> {
        let hex = String::deserialize(deserializer)?;
        if hex.len() != 64 || !hex.is_ascii() {
            return Err(D::Error::custom("invalid sparse digest"));
        }
        let mut digest = [0; 32];
        for (i, byte) in digest.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(D::Error::custom)?;
        }
        Ok(digest)
    }
}

// Preserve the manifest's hex digest. Inside the log each entry is a key,
// little-endian offset and length, and the complete 32-byte digest.
impl Page for Index {
    fn encode(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::with_capacity(2 + 45 * self.len());
        bytes.extend_from_slice(b"I\x01");
        for (&key, block) in self {
            bytes.push(key);
            bytes.extend_from_slice(&block.offset.to_le_bytes());
            bytes.extend_from_slice(&block.length.to_le_bytes());
            bytes.extend_from_slice(&block.digest);
        }
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.starts_with(b"{") {
            return Ok(serde_json::from_slice(bytes)?);
        }
        let data = bytes
            .strip_prefix(b"I\x01")
            .ok_or("unknown sparse index format")?;
        if data.is_empty() || data.len() > 45 * 256 || data.len() % 45 != 0 {
            return Err("invalid sparse index length".into());
        }
        let mut index = Index::new();
        for row in data.chunks_exact(45) {
            let block = Block {
                offset: u64::from_le_bytes(row[1..9].try_into()?),
                length: u32::from_le_bytes(row[9..13].try_into()?),
                digest: row[13..].try_into()?,
            };
            if index.insert(row[0], block).is_some() {
                return Err("duplicate sparse index key".into());
            }
        }
        Ok(index)
    }
}
impl Page for Positions {
    fn encode(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(self)?)
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        Ok(serde_json::from_slice(bytes)?)
    }
}

fn read<T: Page>(log: &mut Log, block: &Block) -> Result<T> {
    let bytes = read_bytes(log, block)?;
    T::decode(&bytes)
}

fn read_bytes(log: &mut Log, block: &Block) -> Result<Vec<u8>> {
    let file = log.reader(block)?;
    if block.length > MAX_BLOCK {
        return Err("invalid sparse block length".into());
    }

    let mut bytes = vec![0; block.length as usize];
    file.seek(SeekFrom::Start(block.address()))?;
    file.read_exact(&mut bytes)?;
    let digest: [u8; 32] = Sha256::digest(&bytes).into();
    if digest != block.digest {
        return Err("damaged sparse mesh block".into());
    }
    Ok(bytes)
}

fn append(log: &mut Log, data: &impl Page) -> Result<Block> {
    let bytes = data.encode()?;
    append_bytes(log, &bytes)
}

fn append_bytes(log: &mut Log, bytes: &[u8]) -> Result<Block> {
    if bytes.len() > MAX_BLOCK as usize {
        return Err("sparse block exceeds size limit".into());
    }
    let address = log.active.seek(SeekFrom::End(0))?;
    let offset = log.offset(address)?;
    let length = u32::try_from(bytes.len())?;
    let digest = Sha256::digest(&bytes).into();
    log.active.write_all(bytes)?;
    Ok(Block {
        offset,
        length,
        digest,
    })
}

// Coordinates retain 256 entries per page. Connectivity uses 32 to bound
// write amplification for small edits. Rewrite shared ancestors only once.
fn rewrite<const BITS: u32, T: Clone>(
    file: &mut Log,
    old: Option<&Block>,
    shift: u32,
    changes: &[(u64, T)],
) -> Result<Block>
where
    BTreeMap<u64, T>: Page,
{
    if shift == 0 {
        let mut page: BTreeMap<u64, T> = match old {
            Some(block) => read(file, block)?,
            None => BTreeMap::new(),
        };
        page.extend(changes.iter().cloned());
        return append(file, &page);
    }

    let mut index: Index = match old {
        Some(block) => read(file, block)?,
        None => Index::new(),
    };
    for group in changes.chunk_by(|a, b| a.0 >> shift == b.0 >> shift) {
        let key = ((group[0].0 >> shift) & ((1 << BITS) - 1)) as u8;
        let next = rewrite::<BITS, _>(file, index.get(&key), shift - BITS, group)?;
        index.insert(key, next);
    }
    file.index(&index)
}

fn collect_rows<const BITS: u32, T>(
    file: &mut Log,
    block: &Block,
    shift: u32,
    ids: Option<&[u64]>,
    rows: &mut BTreeMap<u64, T>,
) -> Result<()>
where
    BTreeMap<u64, T>: Page,
{
    if shift == 0 {
        let mut page: BTreeMap<u64, T> = read(file, block)?;
        if let Some(ids) = ids {
            for id in ids {
                if let Some(value) = page.remove(id) {
                    rows.insert(*id, value);
                }
            }
        } else {
            rows.extend(page);
        }
        return Ok(());
    }

    let index: Index = read(file, block)?;
    if let Some(ids) = ids {
        for group in ids.chunk_by(|a, b| a >> shift == b >> shift) {
            let key = ((group[0] >> shift) & ((1 << BITS) - 1)) as u8;
            if let Some(child) = index.get(&key) {
                collect_rows::<BITS, _>(file, child, shift - BITS, Some(group), rows)?;
            }
        }
    } else {
        for child in index.values() {
            collect_rows::<BITS, _>(file, child, shift - BITS, None, rows)?;
        }
    }
    Ok(())
}

pub(super) fn restore(dir: &Path, manifest: &Manifest, vertices: &mut Positions) -> Result<()> {
    let Some(block) = manifest.positions.as_ref().and_then(Root::coordinates) else {
        return Ok(());
    };

    let mut file = Log::open(dir, manifest, false)?;
    let ids: Vec<_> = vertices.keys().copied().collect();
    collect_rows::<8, _>(&mut file, block, 56, Some(&ids), vertices)
}

pub(super) fn publish(
    root: &Path,
    expected: &str,
    doc: &Document,
    original: &Positions,
    patches: usize,
) -> Result<Writes> {
    let (mut manifest, dir) = current(root)?;
    if manifest.schema != 5 || tag(root)? != expected {
        return Err("mesh changed during save; reopen the workspace".into());
    }

    let mut changes = Vec::new();
    for (id, point) in original {
        let updated = doc.mesh.vertices.get(id).ok_or("missing sparse vertex")?;
        if updated != point {
            changes.push((*id, *updated));
        }
    }

    let mut writes = Writes {
        patches_processed: Some(patches),
        ..Writes::default()
    };
    let mut file = Log::open(&dir, &manifest, true)?;
    if !changes.is_empty() {
        let start = file.active.metadata()?.len();
        let previous = manifest.positions.as_ref().and_then(Root::coordinates);
        let block = rewrite::<8, _>(&mut file, previous, 56, &changes)?;
        match &mut manifest.positions {
            Some(Root::Indexed { coordinates, .. }) => *coordinates = Some(block),
            root => *root = Some(Root::Coordinates(block)),
        }
        writes.bytes_written = (file.active.metadata()?.len() - start) as usize;
        writes.written = 1;
    }

    commit(root, expected, doc, manifest, &dir, &mut file, &mut writes)?;
    Ok(writes)
}

fn commit(
    root: &Path,
    expected: &str,
    doc: &Document,
    mut manifest: Manifest,
    dir: &Path,
    log: &mut Log,
    writes: &mut Writes,
) -> Result<()> {
    let retire = log.maintain(&mut manifest, writes)?;
    if writes.bytes_written != 0 {
        writes.written = 1;
        log.active.sync_data()?;
    }
    manifest.revision = doc.revision().to_string();
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let temp = dir.with_extension(format!("{nonce}.tmp"));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| -> Result<()> {
        file.write_all(toml::to_string(&manifest)?.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if tag(root)? != expected {
            return Err("mesh changed during save; reopen the workspace".into());
        }
        Session::replace_recording(&temp, &root.join(ENTRY))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    } else if retire {
        log.retire(dir);
    }
    result
}

#[test]
fn compact_indexes_accept_legacy_references_and_keep_all_digest_bytes() {
    let mut index = Index::new();
    for key in 0..=u8::MAX {
        index.insert(
            key,
            Block {
                offset: u64::MAX - u64::from(key),
                length: 200,
                digest: [key; 32],
            },
        );
    }
    let bytes = index.encode().unwrap();
    let json = serde_json::to_vec(&index).unwrap();
    assert!(bytes.len() < json.len() / 2);
    for data in [&bytes, &json] {
        let decoded = Index::decode(data).unwrap();
        assert_eq!(serde_json::to_vec(&decoded).unwrap(), json);
    }
    assert!(Index::decode(&bytes[..bytes.len() - 1]).is_err());
    let duplicate = [&bytes[..47], &bytes[2..47]].concat();
    assert!(Index::decode(&duplicate).is_err());
}
