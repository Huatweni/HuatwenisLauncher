//! The road material's normals: gradients made above its branches. A scoped source (`build.rs`): only
//! the program [`crate::emit::by_hash::road_normals`] admits reaches it, so a change here gives that
//! one program a new key in the shader cache and leaves every other translation as it is.

use super::*;

/// Rewrites the module of the road material, nothing where it has another shape.
pub(super) fn apply(m: &mut Module, levels: u8) {
    if m.road_normal_gradients(levels) {
        #[cfg(test)]
        ROAD_REWRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Module {
    /// The road material (d4f7cbbbf181e452) reads the normals of its four
    /// layers each in a branch of its own, all at one of the same two
    /// parallax-corrected coordinate pairs. Neighbouring pixels can leave
    /// out different layers, so the implicit gradient of such a read can
    /// take a pixel that never made the coordinates: a steep normal on a
    /// single pixel, which flashes dark under headlights.
    ///
    /// The gradients of both pairs are made where the pairs join, above
    /// every branch, and each read takes those of the pair it selects. The
    /// reads stay in their branches: no more of them, the same views, and
    /// the same level clamp and sampler bias.
    ///
    /// Nothing changes unless all four reads have this shape. Adapted from
    /// @rison1337's VODKA #1566.
    fn road_normal_gradients(&mut self, levels: u8) -> bool {
        let Some(&sample) = self.func_ids.get("dx.op.sample.f32") else {
            return false;
        };
        let reached = self.reached();
        let blocks = || self.blocks.iter().enumerate().filter(|(b, _)| reached[*b]);
        let mut joins = HashMap::default();
        let mut channels = HashMap::<u32, u32>::default();
        for (block, b) in blocks() {
            joins.extend(b.phis.iter().map(|&id| (V::Inst(id), block)));
            for &id in &b.body {
                if let Op::Extract(V::Inst(read), channel) = self.insts[id as usize].op {
                    *channels.entry(read).or_default() |= 1 << channel;
                }
            }
        }

        // The normals are the only reads of two channels (dmask 3) at a
        // selected pair. Register and block numbers differ between hosts.
        let road_op = |v| match v {
            V::Inst(i) => Some(&self.insts[i as usize].op),
            _ => None,
        };
        let mut sites = Vec::new();
        for (block, b) in blocks() {
            for (at, &id) in b.body.iter().enumerate() {
                let Op::Call(f, args) = &self.insts[id as usize].op else {
                    continue;
                };
                if *f != sample || args.len() != 11 || channels.get(&id) != Some(&3) {
                    continue;
                }
                let (Some(&Op::Select(cond, u, s)), Some(&Op::Select(other, v, t))) =
                    (road_op(args[3]), road_op(args[4]))
                else {
                    continue;
                };
                let uv = [u, v, s, t];
                let Some(&join) = joins.get(&u) else {
                    continue;
                };
                if cond == other && uv.iter().all(|x| joins.get(x) == Some(&join)) {
                    sites.push((block, at, id, cond, join, uv));
                }
            }
        }
        let &[(.., join, uv), _, _, _] = sites.as_slice() else {
            return false;
        };
        let tree = self.dominator_tree();
        if !sites.iter().all(|&(block, .., j, pairs)| {
            j == join && pairs == uv && block != join && Self::dominates(&tree.idom, join, block)
        }) {
            return false;
        }

        // At the end of the join's body: below its phis, above its branch.
        let float = self.float();
        // One level cancels the title's fixed -1 mip sharpening, the second the
        // upscaler's, the third is for the low, near light of headlights: a
        // normal the size of a rendered pixel lights or darkens all of it.
        // Every other read of the material keeps its sharpness.
        let wider = self.f32(f32::from(1u16 << levels).to_bits());
        let gradients = [85, 86].map(|fine| {
            uv.map(|x| {
                let d = self.emit_dx_op(join, "unary.f32", Attr::ReadNone, float, fine, &[x]);
                self.bin(join, Bin::Mul, d, wider)
            })
        });
        let undef = self.undef(float);
        // From the last read of a block to its first: `at` stays right.
        for &(block, at, id, cond, ..) in sites.iter().rev() {
            let rest = self.blocks[block].body.split_off(at);
            let axes = gradients.map(|[u, v, s, t]| {
                let x = self.select(block, cond, u, s);
                [x, self.select(block, cond, v, t), undef]
            });
            let Op::Call(_, args) = &self.insts[id as usize].op else {
                unreachable!()
            };
            // The same arguments, with the gradients before the level clamp.
            let mut args = args[1..].to_vec();
            args.splice(9..9, axes.into_iter().flatten());
            let ret = self.insts[id as usize].ty;
            let V::Inst(read) =
                self.emit_dx_op(block, "sampleGrad.f32", Attr::ReadOnly, ret, 63, &args)
            else {
                unreachable!()
            };
            // The read keeps its number: what extracts from it stands.
            self.blocks[block].body.pop();
            self.insts[id as usize].op = self.insts[read as usize].op.clone();
            self.blocks[block].body.extend(rest);
        }
        // The validator refuses a declaration nothing calls, should these
        // have been the program's only implicit reads.
        self.drop_unused_functions();
        true
    }
}

#[cfg(test)]
static ROAD_REWRITES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[test]
fn road_normal_rule_only_accepts_the_exact_material() {
    let road = 0xd4f7_cbbb_f181_e452;
    for bit in 0..64 {
        assert!(crate::emit::by_hash::road_normals(road ^ (1 << bit)).is_none());
    }
}

/// With the title's own program (`LARP_CORPUS_DXBC_DIR`, local only): rewritten exactly once in
/// every form, and accepted by the validator.
#[test]
#[ignore = "requires the local shader corpus and DXIL validator"]
fn road_program_is_rewritten_and_valid() {
    use crate::emit::{self, validator::Validator};
    let dir = std::env::var_os("LARP_CORPUS_DXBC_DIR").expect("LARP_CORPUS_DXBC_DIR");
    let bytes = std::fs::read(std::path::Path::new(&dir).join("d4f7cbbbf181e452.dxbc")).unwrap();
    let mut validator = Validator::load(Validator::default_path().as_deref()).unwrap();
    for wave in [32, 64] {
        emit::set_host_nvidia(wave == 32);
        emit::set_host_amd(wave == 64);
        emit::set_host_max_wave(wave);
        for translate in [emit::translate, emit::translate_quad_masked] {
            ROAD_REWRITES.store(0, std::sync::atomic::Ordering::Relaxed);
            let mut dxil = translate(&bytes).unwrap().dxil;
            assert_eq!(ROAD_REWRITES.load(std::sync::atomic::Ordering::Relaxed), 1, "wave {wave}");
            validator.validate(&mut dxil).unwrap();
        }
    }
}
