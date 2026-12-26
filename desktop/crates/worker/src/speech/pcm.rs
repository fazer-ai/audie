//! Sound as the bytes of 32-bit floats in little endian.

pub(super) fn to_bytes(pcm: &[f32]) -> Vec<u8> {
    pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect()
}

/// `None` when the bytes are not whole samples.
pub(super) fn from_bytes(bytes: &[u8]) -> Option<Vec<f32>> {
    let (samples, rest) = bytes.as_chunks::<4>();
    let pcm = samples.iter().copied().map(f32::from_le_bytes).collect();
    rest.is_empty().then_some(pcm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_come_back_exactly() {
        let pcm = [0.0, -1.0, 1.0, f32::MIN_POSITIVE, 0.1];
        assert_eq!(from_bytes(&to_bytes(&pcm)).unwrap(), pcm);
        assert_eq!(to_bytes(&[1.0]), [0, 0, 0x80, 0x3f]);
    }

    #[test]
    fn half_a_sample_is_refused() {
        assert!(from_bytes(&[0; 7]).is_none());
    }
}
