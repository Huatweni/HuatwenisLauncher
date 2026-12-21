use std::collections::BTreeSet;

// Most textures have one slice. Keep its levels in the change itself.
// Unusual dimensions retain exact membership without sizing a vector from
// an unchecked slice number.
#[derive(Default)]
pub(crate) struct Completion {
    first: u32,
    other: Vec<u32>,
    overflow: BTreeSet<(u32, u32)>,
}

impl Completion {
    pub(crate) fn extend(&mut self, pieces: impl IntoIterator<Item = (u32, u32)>) {
        for (level, slice) in pieces {
            if level >= 32 || slice >= 2048 {
                self.overflow.insert((level, slice));
            } else if slice == 0 {
                self.first |= 1 << level;
            } else {
                let n = slice as usize;
                if self.other.len() < n {
                    self.other.resize(n, 0);
                }
                self.other[n - 1] |= 1 << level;
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn insert(&mut self, piece: (u32, u32)) {
        self.extend([piece]);
    }

    #[cfg(test)]
    pub(crate) fn remove(&mut self, &(level, slice): &(u32, u32)) {
        if level >= 32 || slice >= 2048 {
            self.overflow.remove(&(level, slice));
        } else if slice == 0 {
            self.first &= !(1 << level);
        } else if let Some(bits) = self.other.get_mut(slice as usize - 1) {
            *bits &= !(1 << level);
        }
    }

    pub(crate) fn missing(&self, from: u32, end: u32, slices: u32) -> usize {
        if end <= from || slices == 0 {
            return 0;
        }
        let count = (end - from) as usize * slices as usize;
        let mask = ((1u64 << end.min(32)) - (1u64 << from.min(32))) as u32;
        let mut present = (self.first & mask).count_ones() as usize;
        for &bits in self.other.iter().take(slices as usize - 1) {
            present += (bits & mask).count_ones() as usize;
        }
        if end > 32 || slices > 2048 {
            present += self
                .overflow
                .iter()
                .filter(|&&(l, s)| (from..end).contains(&l) && s < slices)
                .count();
        }
        count - present
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delayed_last_piece_blocks_completion() {
        let mut c = Completion::default();
        c.extend([(0, 0), (0, 1), (1, 0), (1, 0), (2, 0), (0, 2)]);
        assert_eq!(c.missing(0, 2, 2), 1);
        c.extend([(1, 1)]);
        assert_eq!(c.missing(0, 2, 2), 0);
    }

    #[test]
    fn agrees_with_tree_for_gaps_duplicates_and_wide_arrays() {
        let mut c = Completion::default();
        let mut reference = BTreeSet::new();
        for slice in [0, 1, 3, 7, 2047, 2048, u32::MAX] {
            for level in [0, 1, 1, 3, 15, 31, 32, 34, u32::MAX] {
                c.extend([(level, slice)]);
                reference.insert((level, slice));
            }
            for n in [0, 1, 2, 6, 2048, 2049] {
                for (a, b) in [(0, 0), (5, 2), (0, 1), (1, 16), (0, 32), (31, 35), (32, 34)] {
                    let expected = (a..b)
                        .flat_map(|l| (0..n).map(move |s| (l, s)))
                        .filter(|p| !reference.contains(p))
                        .count();
                    assert_eq!(c.missing(a, b, n), expected);
                }
            }
        }
    }

    #[test]
    #[ignore = "Run optimized for a synthetic completion comparison"]
    fn measure_completion() {
        use std::{hint::black_box, time::Instant};
        for slices in [1, 6, 64] {
            let input: Vec<_> = (0..10)
                .flat_map(|l| (0..slices).map(move |s| (l, s)))
                .collect();
            for tree in [true, false] {
                let start = Instant::now();
                for _ in 0..10000 {
                    let pairs = black_box(&input).iter().copied();
                    let missing = if tree {
                        let mut set = BTreeSet::new();
                        set.extend(pairs);
                        (0..10)
                            .flat_map(|l| (0..slices).map(move |s| (l, s)))
                            .filter(|p| !set.contains(p))
                            .count()
                    } else {
                        let mut c = Completion::default();
                        c.extend(pairs);
                        c.missing(0, 10, slices)
                    };
                    assert_eq!(black_box(missing), 0);
                }
                println!("{slices} slices tree={tree} {:?}", start.elapsed());
            }
        }
    }
}
