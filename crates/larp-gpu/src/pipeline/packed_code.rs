//! Lossless, in-memory packing for code retained by translated shaders.
//! Cached files, cache keys and the bytes used by D3D12 do not change.

use std::borrow::Cow;

const MIN_CODE: usize = 16 * 1024;

/// A packed shader, with enough information to allocate the exact output.
pub(super) struct PackedCode {
    data: Box<[u8]>,
    expanded_len: usize,
}

impl PackedCode {
    /// Keep the ordinary bytes when compression would save less than
    /// a fifth; the output buffer is also limited to that size.
    pub(super) fn take_if_worthwhile(raw: &mut Vec<u8>) -> Option<Self> {
        let expanded_len = raw.len();
        if expanded_len < MIN_CODE {
            return None;
        }
        let cap = expanded_len - expanded_len.div_ceil(5);
        let mut buffer = vec![0; cap];
        let (packed, rc) = zlib_rs::compress_slice(&mut buffer, raw, zlib_rs::DeflateConfig::new(3));
        if rc != zlib_rs::ReturnCode::Ok {
            return None;
        }
        let len = packed.len();
        buffer.truncate(len);
        // Box drops the unused part of the bounded destination allocation.
        let data = buffer.into_boxed_slice();
        *raw = Vec::new();
        Some(Self { data, expanded_len })
    }

    pub(super) fn len(&self) -> usize {
        self.data.len()
    }

    fn unpack(&self) -> Option<Vec<u8>> {
        let mut raw = vec![0; self.expanded_len];
        let (decoded, rc) = zlib_rs::decompress_slice(&mut raw, &self.data, zlib_rs::InflateConfig::default());
        (rc == zlib_rs::ReturnCode::Ok && decoded.len() == self.expanded_len).then_some(raw)
    }
}

pub(super) fn materialize<'a>(plain: &'a [u8], packed: Option<&PackedCode>) -> Option<Cow<'a, [u8]>> {
    match packed {
        None => Some(Cow::Borrowed(plain)),
        Some(code) => code.unpack().map(Cow::Owned),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_code_is_byte_exact_and_releases_plain_storage() {
        let expected: Vec<u8> = (0..128 * 1024).map(|i| (i % 351) as u8).collect();
        let mut raw = expected.clone();
        let packed = PackedCode::take_if_worthwhile(&mut raw).unwrap();
        assert_eq!((raw.len(), raw.capacity()), (0, 0));
        assert!(packed.len() < expected.len() / 4);
        assert_eq!(materialize(&raw, Some(&packed)).unwrap().as_ref(), expected);
    }

    #[test]
    fn small_and_incompressible_buffers_remain_byte_exact_and_borrowed() {
        let mut seed = 0x31eca3a2u32;
        let noise = (0..64 * 1024).map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as u8
        }).collect::<Vec<_>>();
        for expected in [vec![1; MIN_CODE - 1], noise] {
            let mut raw = expected.clone();
            assert!(PackedCode::take_if_worthwhile(&mut raw).is_none());
            let restored = materialize(&raw, None).unwrap();
            assert!(matches!(restored, Cow::Borrowed(_)));
            assert_eq!(restored.as_ref(), expected);
        }
    }

    #[test]
    fn damaged_packed_data_is_not_passed_to_the_driver() {
        let mut raw = vec![5; MIN_CODE];
        let mut packed = PackedCode::take_if_worthwhile(&mut raw).unwrap();
        packed.data[0] ^= 0xff;
        assert!(materialize(&raw, Some(&packed)).is_none());
    }
}
