//! The ambient shade under and between things: more directions around each pixel. A scoped source
//! (`build.rs`): only the programs [`crate::emit::by_hash::shade_taps`] admits reach it, so a change
//! here gives those programs a new key in the shader cache and leaves every other translation as it
//! is.

use super::*;

/// Rewrites a program of the ambient shade to look around `times` times as often; nothing where it
/// has another shape.
pub(super) fn apply(m: &mut Module, times: u8) {
    let _made = m.ambient_shade_taps(times);
    #[cfg(test)]
    SHADE_TAPS.store(_made, std::sync::atomic::Ordering::Relaxed);
}

/// What the further looks change of a pixel's random word. Its first byte turns the two directions
/// within a quarter of a circle, its second moves the two steps along them within half their length:
/// the highest bit of each is the middle between, the next one the quarters.
const TURNS: [u32; 3] = [0x8080, 0x40c0, 0xc040];

impl Module {
    /// `CS_ScreenSpaceBentCones*` look from each pixel through the depth picture along two lines, two
    /// steps to each side, turned at random per pixel and frame, and lean on the frames before for
    /// the rest. Below a car that drives there are none: the soft shade around it is a scatter of
    /// dark and bright pixels.
    ///
    /// Everything computed from the pixel's random word up to where branches join or something is
    /// written is made again with the word changed, and the average of all takes its place.
    fn ambient_shade_taps(&mut self, times: u8) -> usize {
        let reached = self.reached();
        let Some(word) = self.random_word(&reached) else {
            return 0;
        };
        let turns = &TURNS[..usize::from(times).clamp(2, 4) - 1];
        // What comes from the word, in any order: a value's operands are looked at first.
        let mut from = HashMap::<V, bool>::default();
        from.insert(word, true);
        let mut made = Vec::<u32>::new();
        for b in (0..self.blocks.len()).filter(|&b| reached[b]) {
            for &id in &self.blocks[b].body {
                if V::Inst(id) != word && self.is_shade(V::Inst(id), &mut from) {
                    made.push(id);
                }
            }
            if let Some(Term::CondBr(c, ..)) = self.blocks[b].term
                && self.is_shade(c, &mut from)
            {
                return 0;
            }
        }
        let own = |v: V| from.get(&v) == Some(&true);
        // Who reads the results: joins and everything with an effect.
        let mut results = Vec::<V>::new();
        for b in (0..self.blocks.len()).filter(|&b| reached[b]) {
            for &id in self.blocks[b].phis.iter().chain(&self.blocks[b].body) {
                if own(V::Inst(id)) {
                    continue;
                }
                let mut op = self.insts[id as usize].op.clone();
                map_operands(&mut op, |v| {
                    if own(v) && !results.contains(&v) {
                        results.push(v);
                    }
                    v
                });
            }
        }
        // Each result as the float it is.
        let float = self.float();
        let mut floats = Vec::with_capacity(results.len());
        for &r in &results {
            let V::Inst(i) = r else { return 0 };
            if self.type_of(r) == float {
                floats.push((r, false));
            } else if let Op::Cast(Cast::Bitcast, f) = self.insts[i as usize].op
                && self.type_of(f) == float
                && own(f)
            {
                floats.push((f, true));
            } else {
                return 0;
            }
        }
        if results.is_empty() {
            return 0;
        }
        let mut place = HashMap::<u32, usize>::default();
        for (b, block) in self.blocks.iter().enumerate() {
            place.extend(block.body.iter().map(|&id| (id, b)));
        }
        // The copies first, all of them, then each right below what it copies.
        let mut below = HashMap::<u32, Vec<u32>>::default();
        let V::Inst(word_id) = word else { return 0 };
        let mut looks = Vec::<HashMap<V, V>>::new();
        for &turn in turns {
            let mut copy = HashMap::<V, V>::default();
            let turn = self.i32(turn);
            let mut held = Vec::new();
            let other = self.held(self.type_of(word), Op::Bin(Bin::Xor, word, turn, 0), &mut held);
            copy.insert(word, other);
            below.entry(word_id).or_default().extend(held);
            for &id in &made {
                let Inst { ty, op } = self.insts[id as usize].clone();
                let mut held = Vec::new();
                let c = self.held(ty, op, &mut held);
                copy.insert(V::Inst(id), c);
                below.entry(id).or_default().extend(held);
            }
            for &id in &made {
                let V::Inst(c) = copy[&V::Inst(id)] else { unreachable!() };
                map_operands(&mut self.insts[c as usize].op, |v| copy.get(&v).copied().unwrap_or(v));
            }
            looks.push(copy);
        }
        // The averages.
        let share = self.f32((1.0 / (looks.len() + 1) as f32).to_bits());
        let mut mean = HashMap::<V, V>::default();
        for (&r, &(f, bits)) in results.iter().zip(&floats) {
            let mut held = Vec::new();
            let mut sum = f;
            for look in &looks {
                sum = self.held(float, Op::Bin(Bin::Add, sum, look[&f], 0), &mut held);
            }
            let mut m = self.held(float, Op::Bin(Bin::Mul, sum, share, 0), &mut held);
            if bits {
                m = self.held(self.type_of(r), Op::Cast(Cast::Bitcast, m), &mut held);
            }
            mean.insert(r, m);
            let V::Inst(at) = f else { return 0 };
            below.entry(at).or_default().extend(held);
        }
        for b in (0..self.blocks.len()).filter(|&b| reached[b]) {
            for &id in self.blocks[b].phis.iter().chain(&self.blocks[b].body) {
                if own(V::Inst(id)) || !place.contains_key(&id) && !self.blocks[b].phis.contains(&id) {
                    continue;
                }
                map_operands(&mut self.insts[id as usize].op, |v| mean.get(&v).copied().unwrap_or(v));
            }
        }
        for block in &mut self.blocks {
            let mut body = Vec::with_capacity(block.body.len());
            for &id in &block.body {
                body.push(id);
                if let Some(more) = below.remove(&id) {
                    body.extend(more);
                }
            }
            block.body = body;
        }
        made.len()
    }

    /// An instruction that is in no block yet.
    fn held(&mut self, ty: Ty, op: Op, held: &mut Vec<u32>) -> V {
        let i = self.insts.len() as u32;
        self.insts.push(Inst { ty, op });
        held.push(i);
        V::Inst(i)
    }

    /// The word whose first and second bytes are both made floats: the pixel's random numbers.
    fn random_word(&self, reached: &[bool]) -> Option<V> {
        let op = |v| match v {
            V::Inst(i) => Some(&self.insts[i as usize].op),
            _ => None,
        };
        let byte = |v: V| -> Option<(V, u32)> {
            let Some(&Op::Bin(Bin::And, x, m, _)) = op(v) else { return None };
            if self.int_k(m) != Some((32, 255)) {
                return None;
            }
            match op(x) {
                Some(&Op::Bin(Bin::LShr, w, by, _)) if self.int_k(by) == Some((32, 8)) => Some((w, 1)),
                _ => Some((x, 0)),
            }
        };
        let mut seen: [Vec<V>; 2] = Default::default();
        for (_, b) in self.blocks.iter().enumerate().filter(|(b, _)| reached[*b]) {
            for &id in &b.body {
                if let Op::Cast(Cast::UiToFp, v) = self.insts[id as usize].op
                    && let Some((w, which)) = byte(v)
                {
                    seen[which as usize].push(w);
                }
            }
        }
        let mut both = seen[0].iter().filter(|w| seen[1].contains(w));
        let word = *both.next()?;
        both.all(|&w| w == word).then_some(word)
    }

    /// Whether `v` is computed from the random word: arithmetic, and reads of the depth picture.
    fn is_shade(&self, v: V, from: &mut HashMap<V, bool>) -> bool {
        let V::Inst(i) = v else { return false };
        if let Some(&known) = from.get(&v) {
            return known;
        }
        let mut op = self.insts[i as usize].op.clone();
        let plain = match &op {
            Op::Phi(_) | Op::Load(_) | Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) | Op::Gep(..) => false,
            Op::Call(f, _) => {
                let f = &self.funcs[*f as usize];
                effect(f) == Effect::Pure || f.name == "dx.op.sampleLevel.f32"
            }
            _ => true,
        };
        let mut hit = false;
        if plain {
            map_operands(&mut op, |x| {
                hit |= self.is_shade(x, from);
                x
            });
        }
        from.insert(v, hit);
        hit
    }
}

#[cfg(test)]
static SHADE_TAPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// With the title's own programs (`LARP_CORPUS_DXBC_DIR`, local only): every one rewritten, in every
/// form, and accepted by the validator.
#[test]
#[ignore = "requires the local shader corpus and DXIL validator"]
fn ambient_shade_programs_take_more_directions_and_are_valid() {
    use crate::emit::{self, validator::Validator};
    let dir = std::env::var_os("LARP_CORPUS_DXBC_DIR").expect("LARP_CORPUS_DXBC_DIR");
    let mut validator = Validator::load(Validator::default_path().as_deref()).unwrap();
    for hash in crate::emit::by_hash::AMBIENT_SHADE {
        let bytes = std::fs::read(std::path::Path::new(&dir).join(format!("{hash:016x}.dxbc"))).unwrap();
        for wave in [32, 64] {
            emit::set_host_nvidia(wave == 32);
            emit::set_host_amd(wave == 64);
            emit::set_host_max_wave(wave);
            for translate in [emit::translate, emit::translate_quad_masked] {
                SHADE_TAPS.store(0, std::sync::atomic::Ordering::Relaxed);
                let mut dxil = translate(&bytes).unwrap().dxil;
                let made = SHADE_TAPS.load(std::sync::atomic::Ordering::Relaxed);
                println!("{hash:016x} wave {wave}: {made} instructions, {} bytes", dxil.len());
                assert!(made >= 300, "{hash:016x} wave {wave}: {made}");
                validator.validate(&mut dxil).unwrap();
            }
        }
    }
}
