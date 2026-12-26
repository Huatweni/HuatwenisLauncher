//! The lamp shadow masks: more directions around each pixel. A scoped source (`build.rs`): only
//! the programs [`crate::emit::by_hash::lamp_taps`] admits reach it, so a change here gives those
//! programs a new key in the shader cache and leaves every other translation as it is.

use super::*;

/// Rewrites a lamp shadow mask program to `spokes` directions a pixel; nothing where it has another
/// shape.
pub(super) fn apply(m: &mut Module, spokes: u8) {
    let _made = m.lamp_shadow_taps(spokes);
    #[cfg(test)]
    LAMP_TAPS.store(_made, std::sync::atomic::Ordering::Relaxed);
}

/// The random direction of one place of the program: its sine and cosine, and both turned (and
/// drawn in a little) for each further direction.
struct Turned {
    sine: V,
    cosine: V,
    more: Vec<(V, V)>,
}

impl Module {
    /// `CS_GenerateShadowMasks*` compare each pixel with a lamp's shadow map at three distances
    /// along one direction, random per pixel and frame. Three yes-or-no answers are four shades:
    /// a moving shadow's edge, which no earlier frame can smooth, is a saw of dark and bright
    /// pixels.
    ///
    /// Every compare whose coordinates come from that direction is made again with the direction
    /// turned by a third of a circle (`spokes` of 3) and stands for the average of all. What the
    /// title computed ahead of it (the search for what casts the shadow, the width of the edge)
    /// stays, so the shadows keep their softness. The checkerboard variants give the neighbour the
    /// opposite direction: with an odd count both together cover twice as many.
    fn lamp_shadow_taps(&mut self, spokes: u8) -> usize {
        let Some(&compare) = self.func_ids.get("dx.op.sampleCmpLevelZero.f32") else {
            return 0;
        };
        let reached = self.reached();
        let turned = self.turned_directions(&reached, spokes);
        if turned.is_empty() {
            return 0;
        }
        let mut seeds = HashMap::<V, (usize, bool)>::default();
        for (n, t) in turned.iter().enumerate() {
            seeds.insert(t.sine, (n, false));
            seeds.insert(t.cosine, (n, true));
        }
        let mut extracts = HashMap::<u32, Vec<u32>>::default();
        for (_, b) in self.blocks.iter().enumerate().filter(|(b, _)| reached[*b]) {
            for &id in &b.body {
                if let Op::Extract(V::Inst(read), 0) = self.insts[id as usize].op {
                    extracts.entry(read).or_default().push(id);
                }
            }
        }
        let mut from = HashMap::<V, bool>::default();
        let share = self.f32((1.0 / f32::from(spokes)).to_bits());
        let mut made = 0;
        for block in (0..self.blocks.len()).filter(|&b| reached[b]) {
            let mut at = self.blocks[block].body.len();
            while at > 0 {
                at -= 1;
                let id = self.blocks[block].body[at];
                let Op::Call(f, args) = &self.insts[id as usize].op else {
                    continue;
                };
                if *f != compare || !extracts.contains_key(&id) {
                    continue;
                }
                let args = args.clone();
                // Not one by one: `any` would stop at the first and leave the others unseen.
                let hit = args.iter().filter(|&&a| self.comes_from(a, &seeds, &mut from)).count();
                if hit == 0 {
                    continue;
                }
                let rest = self.blocks[block].body.split_off(at + 1);
                let ret = self.insts[id as usize].ty;
                let mut sum = self.extract(block, V::Inst(id), 0);
                for k in 0..usize::from(spokes) - 1 {
                    let mut copies = HashMap::<V, V>::default();
                    let again: Vec<V> =
                        args.iter().map(|&a| self.copy_turned(block, a, k, &turned, &seeds, &from, &mut copies)).collect();
                    let read = self.push(block, ret, Op::Call(compare, again));
                    let lit = self.extract(block, read, 0);
                    sum = self.bin(block, Bin::Add, sum, lit);
                }
                for &e in &extracts[&id] {
                    self.insts[e as usize].op = Op::Bin(Bin::Mul, sum, share, 0);
                }
                self.blocks[block].body.extend(rest);
                made += 1;
            }
        }
        made
    }

    /// Each sine and cosine of one angle in one block, with the further directions made below both.
    fn turned_directions(&mut self, reached: &[bool], spokes: u8) -> Vec<Turned> {
        let Some(&unary) = self.func_ids.get("dx.op.unary.f32") else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for block in (0..self.blocks.len()).filter(|&b| reached[b]) {
            let mut angles: Vec<(V, [Option<(usize, V)>; 2])> = Vec::new();
            for (at, &id) in self.blocks[block].body.iter().enumerate() {
                let Op::Call(f, args) = &self.insts[id as usize].op else {
                    continue;
                };
                let &[code, angle] = args.as_slice() else {
                    continue;
                };
                // dx.op 12 is the cosine, 13 the sine
                let Some((32, code @ (12 | 13))) = self.int_k(code).filter(|_| *f == unary) else {
                    continue;
                };
                let n = angles.iter().position(|a| a.0 == angle).unwrap_or_else(|| {
                    angles.push((angle, [None; 2]));
                    angles.len() - 1
                });
                angles[n].1[(code == 13) as usize] = Some((at, V::Inst(id)));
            }
            // From the last to the first: the places found stay right.
            let mut pairs: Vec<_> = angles
                .into_iter()
                .filter_map(|(_, [c, s])| c.zip(s).map(|((a, c), (b, s))| (a.max(b), c, s)))
                .collect();
            pairs.sort_by_key(|p| std::cmp::Reverse(p.0));
            for (at, cosine, sine) in pairs {
                let rest = self.blocks[block].body.split_off(at + 1);
                let more = (1..spokes)
                    .map(|k| {
                        let turn = std::f32::consts::TAU * f32::from(k) / f32::from(spokes);
                        // Drawn in a little, so that the distances differ as well as the
                        // directions; never past the title's own reach.
                        let reach = 1.0 - 0.3 * f32::from(k) / f32::from(spokes);
                        let [a, b, minus] = [turn.cos() * reach, turn.sin() * reach, -turn.sin() * reach]
                            .map(|x| self.f32(x.to_bits()));
                        let mut mix = |p, x, q, y| {
                            let l = self.bin(block, Bin::Mul, p, x);
                            let r = self.bin(block, Bin::Mul, q, y);
                            self.bin(block, Bin::Add, l, r)
                        };
                        (mix(sine, a, cosine, b), mix(cosine, a, sine, minus))
                    })
                    .collect();
                self.blocks[block].body.extend(rest);
                out.push(Turned { sine, cosine, more });
            }
        }
        out
    }

    /// Whether `v` is arithmetic on a random direction. Ends where branches join and at every read
    /// of memory or of other lanes: what those give is the title's, for all directions alike.
    fn comes_from(&self, v: V, seeds: &HashMap<V, (usize, bool)>, from: &mut HashMap<V, bool>) -> bool {
        let V::Inst(i) = v else { return false };
        if seeds.contains_key(&v) {
            return true;
        }
        if let Some(&known) = from.get(&v) {
            return known;
        }
        let mut op = self.insts[i as usize].op.clone();
        let plain = match &op {
            Op::Phi(_) | Op::Load(_) | Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) | Op::Gep(..) => false,
            Op::Call(f, _) => effect(&self.funcs[*f as usize]) == Effect::Pure,
            _ => true,
        };
        let mut hit = false;
        if plain {
            map_operands(&mut op, |x| {
                hit |= self.comes_from(x, seeds, from);
                x
            });
        }
        from.insert(v, hit);
        hit
    }

    /// `v` for the direction `k`, made at the end of `block`.
    #[allow(clippy::too_many_arguments)]
    fn copy_turned(
        &mut self,
        block: usize,
        v: V,
        k: usize,
        turned: &[Turned],
        seeds: &HashMap<V, (usize, bool)>,
        from: &HashMap<V, bool>,
        copies: &mut HashMap<V, V>,
    ) -> V {
        if let Some(&(n, cosine)) = seeds.get(&v) {
            let (s, c) = turned[n].more[k];
            return if cosine { c } else { s };
        }
        let V::Inst(i) = v else { return v };
        if from.get(&v) != Some(&true) {
            return v;
        }
        if let Some(&c) = copies.get(&v) {
            return c;
        }
        let mut op = self.insts[i as usize].op.clone();
        map_operands(&mut op, |x| self.copy_turned(block, x, k, turned, seeds, from, copies));
        let ty = self.insts[i as usize].ty;
        let c = self.push(block, ty, op);
        copies.insert(v, c);
        c
    }
}

#[cfg(test)]
static LAMP_TAPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// With the title's own programs (`LARP_CORPUS_DXBC_DIR`, local only): every one rewritten, in every
/// form, and accepted by the validator.
#[test]
#[ignore = "requires the local shader corpus and DXIL validator"]
fn lamp_programs_take_more_directions_and_are_valid() {
    use crate::emit::{self, validator::Validator};
    let dir = std::env::var_os("LARP_CORPUS_DXBC_DIR").expect("LARP_CORPUS_DXBC_DIR");
    let mut validator = Validator::load(Validator::default_path().as_deref()).unwrap();
    for hash in crate::emit::by_hash::LAMP_MASKS {
        let bytes = std::fs::read(std::path::Path::new(&dir).join(format!("{hash:016x}.dxbc"))).unwrap();
        for wave in [32, 64] {
            emit::set_host_nvidia(wave == 32);
            emit::set_host_amd(wave == 64);
            emit::set_host_max_wave(wave);
            for translate in [emit::translate, emit::translate_quad_masked] {
                LAMP_TAPS.store(0, std::sync::atomic::Ordering::Relaxed);
                let mut dxil = translate(&bytes).unwrap().dxil;
                let made = LAMP_TAPS.load(std::sync::atomic::Ordering::Relaxed);
                println!("{hash:016x} wave {wave}: {made} compares");
                assert!(made >= 8, "{hash:016x} wave {wave}: {made}");
                validator.validate(&mut dxil).unwrap();
            }
        }
    }
}
