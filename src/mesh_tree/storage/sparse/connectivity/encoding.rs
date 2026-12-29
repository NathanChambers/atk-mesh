//! Compact schema 5 connectivity leaves. Existing JSON leaves remain readable.
use super::{Face, Vertex};
use crate::mesh_tree::Result;
use crate::mesh_tree::storage::sparse::Page;
use std::collections::BTreeMap;

// Unsigned LEB128, bounded to the ten bytes needed for a u64.
fn put(bytes: &mut Vec<u8>, mut value: u64) {
    while value >= 128 {
        bytes.push(value as u8 | 0x80);
        value >>= 7;
    }
    bytes.push(value as u8);
}

fn take(bytes: &mut &[u8]) -> Result<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first().ok_or("truncated connectivity page")?;
        *bytes = rest;
        if shift == 63 && byte > 1 {
            return Err("connectivity integer overflow".into());
        }
        value |= u64::from(byte & 127) << shift;
        if byte < 128 {
            return Ok(value);
        }
    }
    Err("invalid connectivity integer".into())
}

// Zigzag-encode differences modulo 2^64 so rings retain their original order.
fn put_ids<'a>(
    bytes: &mut Vec<u8>,
    mut previous: u64,
    ids: impl ExactSizeIterator<Item = &'a u64>,
) {
    put(bytes, ids.len() as u64);
    for &id in ids {
        let delta = id.wrapping_sub(previous) as i64;
        put(bytes, ((delta << 1) ^ (delta >> 63)) as u64);
        previous = id;
    }
}

fn take_ids(bytes: &mut &[u8], mut previous: u64, limit: u64) -> Result<Vec<u64>> {
    let count = take(bytes)?;
    if count > limit {
        return Err("oversized connectivity list".into());
    }
    let mut ids = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let value = take(bytes)?;
        let delta = (value >> 1) ^ (value & 1).wrapping_neg();
        previous = previous.wrapping_add(delta);
        ids.push(previous);
    }
    Ok(ids)
}

trait Row: Sized {
    const TAG: u8;
    fn write(&self, id: u64, bytes: &mut Vec<u8>);
    fn read(id: u64, bytes: &mut &[u8]) -> Result<Self>;
}

impl Row for Vertex {
    const TAG: u8 = b'V';

    fn write(&self, id: u64, bytes: &mut Vec<u8>) {
        put(bytes, self.object);
        // Low mantissa bytes are often zero. Keep all bits, including signed zero.
        for value in self.point {
            put(bytes, value.to_bits().swap_bytes());
        }
        put_ids(bytes, id, self.incident.iter());
    }

    fn read(id: u64, bytes: &mut &[u8]) -> Result<Self> {
        let object = take(bytes)?;
        let mut point = [0.0; 3];
        for value in &mut point {
            *value = f64::from_bits(take(bytes)?.swap_bytes());
            if !value.is_finite() {
                return Err("invalid connectivity coordinate".into());
            }
        }
        let incident = take_ids(bytes, id, 512)?.into_iter().collect();
        Ok(Self {
            object,
            point,
            incident,
        })
    }
}

impl Row for Face {
    const TAG: u8 = b'F';

    fn write(&self, id: u64, bytes: &mut Vec<u8>) {
        put(bytes, self.patch as u64);
        put_ids(bytes, id, self.ring.iter());
        put_ids(bytes, 0, self.components.iter());
    }

    fn read(id: u64, bytes: &mut &[u8]) -> Result<Self> {
        let patch = usize::try_from(take(bytes)?)?;
        let ring = take_ids(bytes, id, 512)?;
        if ring.len() < 3 {
            return Err("invalid connectivity face".into());
        }
        let components = take_ids(bytes, 0, 64)?.into_iter().collect();
        Ok(Self {
            patch,
            ring,
            components,
        })
    }
}

// A leaf covers 32 consecutive IDs. Store their common prefix and occupancy once.
impl<T: Row + serde::de::DeserializeOwned> Page for BTreeMap<u64, T> {
    fn encode(&self) -> Result<Vec<u8>> {
        let (&first, _) = self.first_key_value().ok_or("empty connectivity page")?;
        let base = first & !31;
        let mut mask = 0u32;
        for &id in self.keys() {
            if id - base >= 32 {
                return Err("connectivity page spans multiple ID ranges".into());
            }
            mask |= 1 << (id - base);
        }
        let mut bytes = vec![T::TAG, 1];
        put(&mut bytes, base >> 5);
        bytes.extend_from_slice(&mask.to_le_bytes());
        for (&id, row) in self {
            row.write(id, &mut bytes);
        }
        Ok(bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.starts_with(b"{") {
            return Ok(serde_json::from_slice(bytes)?);
        }
        let mut input = bytes
            .strip_prefix(&[T::TAG, 1])
            .ok_or("unknown connectivity page format")?;
        let base = take(&mut input)?
            .checked_mul(32)
            .ok_or("invalid connectivity page base")?;
        let (mask, mut data) = input
            .split_at_checked(4)
            .ok_or("missing connectivity mask")?;
        let mut mask = u32::from_le_bytes(mask.try_into()?);
        let mut rows = BTreeMap::new();
        while mask != 0 {
            let id = base + u64::from(mask.trailing_zeros());
            let row = T::read(id, &mut data)?;
            rows.insert(id, row);
            mask &= mask - 1;
        }
        if rows.is_empty() || !data.is_empty() {
            return Err("invalid connectivity page size".into());
        }
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_vertex_bits_sparse_ids_and_old_pages() {
        let point = [-0.0, f64::from_bits(1), f64::MAX];
        let vertex = Vertex {
            object: u64::MAX,
            point,
            incident: [1, 128, 123456, u64::MAX].into(),
        };
        let rows = BTreeMap::from([(0, vertex.clone()), (31, vertex)]);
        let encoded = rows.encode().unwrap();
        let legacy = serde_json::to_vec(&rows).unwrap();
        assert!(encoded.len() < legacy.len());

        for bytes in [encoded, legacy] {
            let decoded = BTreeMap::<u64, Vertex>::decode(&bytes).unwrap();
            assert_eq!(decoded.len(), 2);
            for id in [0, 31] {
                assert_eq!(
                    decoded[&id].point.map(f64::to_bits),
                    point.map(f64::to_bits)
                );
                assert_eq!(decoded[&id].object, u64::MAX);
                assert_eq!(decoded[&id].incident, rows[&id].incident);
            }
        }
    }

    #[test]
    fn retains_face_order_and_rejects_damaged_pages() {
        let face = Face {
            patch: 310,
            ring: vec![u64::MAX, 1, 1 << 63, 0, 18],
            components: [1, 507].into(),
        };
        let rows = BTreeMap::from([(u64::MAX, face)]);
        let mut bytes = rows.encode().unwrap();
        let decoded = BTreeMap::<u64, Face>::decode(&bytes).unwrap();
        assert!(decoded == rows);
        for end in 0..bytes.len() {
            assert!(BTreeMap::<u64, Face>::decode(&bytes[..end]).is_err());
        }
        assert!(BTreeMap::<u64, Vertex>::decode(&bytes).is_err());
        bytes.push(0);
        assert!(BTreeMap::<u64, Face>::decode(&bytes).is_err());
        assert!(take(&mut &[0xff; 10][..]).is_err());
    }
}
