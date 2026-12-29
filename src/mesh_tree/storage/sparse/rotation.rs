//! Copy live pages incrementally between two append-only files. The published
//! roots identify every live page, including while a migration is in progress.
use super::*;

pub(in crate::mesh_tree::storage) const SECOND: &str = "positions.spare";
const MIN_LIMIT: u64 = 64 * 1024;
const COPY_BUDGET: u64 = 32 * 1024;

// Keep offsets positive in TOML. A mixed subtree still reaches the other file.
const BANK: u64 = 1 << 62;
const MIXED: u64 = 1 << 61;
const ADDRESS: u64 = MIXED - 1;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(in crate::mesh_tree::storage) struct Rotation {
    secondary: bool,
    copying: bool,
    limit: u64,
}

impl Rotation {
    pub(in crate::mesh_tree::storage) fn new(size: u64) -> Self {
        Self {
            secondary: false,
            copying: false,
            limit: limit(size),
        }
    }

    pub(in crate::mesh_tree::storage) fn requires_second(self) -> bool {
        if self.copying {
            return true;
        }
        self.secondary
    }

    fn bank(self) -> u64 {
        if self.secondary { BANK } else { 0 }
    }
}

fn limit(size: u64) -> u64 {
    MIN_LIMIT.max(size.saturating_mul(2))
}

fn path(dir: &Path, secondary: bool) -> PathBuf {
    dir.join(if secondary { SECOND } else { LOG })
}

fn open_file(path: &Path, write: bool) -> Result<fs::File> {
    let metadata = fs::symlink_metadata(path)?;
    check_link(&metadata)?;
    if !metadata.is_file() {
        return Err("expected a sparse log file".into());
    }
    Ok(fs::OpenOptions::new().read(true).append(write).open(path)?)
}

// Replace only an inactive slot. An interrupted replacement leaves the old
// file or an empty file, and readers with an open handle keep their snapshot.
fn clear(dir: &Path, secondary: bool) -> Result<()> {
    let dest = path(dir, secondary);
    let metadata = match fs::symlink_metadata(&dest) {
        Ok(metadata) => metadata,
        Err(error) if secondary && error.kind() == std::io::ErrorKind::NotFound => {
            fs::File::create_new(dest)?;
            return Ok(());
        }
        Err(error) => return Err(error.into()),
    };
    check_link(&metadata)?;
    if !metadata.is_file() {
        return Err("expected a sparse log file".into());
    }
    if metadata.len() == 0 {
        return Ok(());
    }

    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let temp = dir.with_extension(format!("reset-{nonce}.tmp"));
    drop(fs::File::create_new(&temp)?);
    if let Err(error) = Session::replace_recording(&temp, &dest) {
        let _ = fs::remove_file(temp);
        return Err(error.into());
    }
    Ok(())
}

pub(in crate::mesh_tree::storage) struct Log {
    pub(in crate::mesh_tree::storage) active: fs::File,
    other: Option<fs::File>,
    rotation: Rotation,
}

impl Log {
    pub(in crate::mesh_tree::storage) fn create(dir: &Path) -> Result<Self> {
        let active = fs::File::create_new(dir.join(LOG))?;
        Ok(Self {
            active,
            other: None,
            rotation: Rotation::new(0),
        })
    }

    pub(super) fn open(dir: &Path, manifest: &Manifest, write: bool) -> Result<Self> {
        // A legacy generation reserves the optional slot in its first commit.
        // Never adopt an unrelated file already present under that name.
        if write && manifest.rotation.is_none() {
            match fs::symlink_metadata(dir.join(SECOND)) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
                Ok(_) => return Err("unexpected file in sparse log slot".into()),
            }
        }
        let mut rotation = manifest.rotation.unwrap_or_else(|| Rotation::new(0));
        let mut active = open_file(&path(dir, rotation.secondary), write)?;
        let mut other = None;
        if rotation.copying {
            other = Some(open_file(&path(dir, !rotation.secondary), false)?);
        } else if write && manifest.rotation.is_some() && active.metadata()?.len() >= rotation.limit
        {
            if let Some(roots) = &manifest.positions {
                if !roots.complete(rotation.bank()) {
                    return Err("inconsistent sparse log rotation".into());
                }
            }
            rotation.secondary = !rotation.secondary;
            rotation.copying = true;
            clear(dir, rotation.secondary)?;
            other = Some(active);
            active = open_file(&path(dir, rotation.secondary), true)?;
        }
        Ok(Self {
            active,
            other,
            rotation,
        })
    }

    pub(super) fn reader(&mut self, block: &Block) -> Result<&mut fs::File> {
        if block.offset & BANK == self.rotation.bank() {
            return Ok(&mut self.active);
        }
        self.other
            .as_mut()
            .ok_or_else(|| "missing sparse log slot".into())
    }

    pub(super) fn offset(&self, address: u64) -> Result<u64> {
        if address > ADDRESS {
            return Err("sparse log offset overflow".into());
        }
        Ok(address | self.rotation.bank())
    }

    pub(super) fn index(&mut self, entries: &Index) -> Result<Block> {
        let mut block = append(self, entries)?;
        let bank = self.rotation.bank();
        if entries.values().any(|child| !child.complete(bank)) {
            block.offset |= MIXED;
        }
        Ok(block)
    }

    // Move at most one budget plus a final leaf and its ancestor path.
    // Completed branches never need another visit during this rotation.
    fn relocate(&mut self, block: &mut Block, depth: usize, budget: &mut u64) -> Result<()> {
        if *budget == 0 || block.complete(self.rotation.bank()) {
            return Ok(());
        }
        if depth == 0 {
            let bytes = read_bytes(self, block)?;
            *block = append_bytes(self, &bytes)?;
        } else {
            let mut entries: Index = read(self, block)?;
            for child in entries.values_mut() {
                self.relocate(child, depth - 1, budget)?;
                if *budget == 0 {
                    break;
                }
            }
            *block = self.index(&entries)?;
        }
        *budget = budget.saturating_sub(u64::from(block.length));
        Ok(())
    }

    pub(super) fn maintain(
        &mut self,
        manifest: &mut Manifest,
        writes: &mut Writes,
    ) -> Result<bool> {
        if !self.rotation.copying {
            manifest.rotation = Some(self.rotation);
            return Ok(false);
        }
        let roots = manifest
            .positions
            .as_mut()
            .ok_or("missing sparse log roots")?;
        let start = self.active.metadata()?.len();
        let mut budget = COPY_BUDGET.max(2 * writes.bytes_written as u64);
        if let Root::Indexed { connectivity, .. } = roots {
            self.relocate(&mut connectivity.vertices, 12, &mut budget)?;
            self.relocate(&mut connectivity.faces, 12, &mut budget)?;
        }
        if let Some(points) = roots.coordinates_mut() {
            self.relocate(points, 7, &mut budget)?;
        }
        let end = self.active.metadata()?.len();
        writes.maintenance_bytes = Some(end - start);
        writes.bytes_written += (end - start) as usize;
        let finished = roots.complete(self.rotation.bank());
        if finished {
            self.rotation.copying = false;
            self.rotation.limit = limit(end);
        }
        manifest.rotation = Some(self.rotation);
        Ok(finished)
    }

    pub(super) fn retire(&self, dir: &Path) {
        // Cleanup is best effort after publication. The next rotation retries it.
        let _ = clear(dir, !self.rotation.secondary);
    }
}

impl Block {
    pub(super) fn address(&self) -> u64 {
        self.offset & ADDRESS
    }

    fn complete(&self, bank: u64) -> bool {
        self.offset & (BANK | MIXED) == bank
    }
}

impl Root {
    fn coordinates_mut(&mut self) -> Option<&mut Block> {
        match self {
            Self::Coordinates(block) => Some(block),
            Self::Indexed { coordinates, .. } => coordinates.as_mut(),
        }
    }

    fn complete(&self, bank: u64) -> bool {
        if let Self::Indexed { connectivity, .. } = self {
            if !connectivity.vertices.complete(bank) || !connectivity.faces.complete(bank) {
                return false;
            }
        }
        self.coordinates().is_none_or(|block| block.complete(bank))
    }
}
