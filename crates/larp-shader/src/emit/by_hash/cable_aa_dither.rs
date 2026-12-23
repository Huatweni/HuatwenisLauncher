// The entries of `by_hash::CABLE_AA_DITHER`: data only, read by the code there (which says what
// an entry means); not part of the translator's identity (`crate::sources`): each
// program's cache key takes what applies to it (`crate::emit::rules_for`).
//
// Ported 2026-12-23 from Pina Colada v2.PINA.33 (GPL-3.0), after larp-more-better #682.
// 0x98 is the last `v_fract_f32 v4, v4` of the interleaved gradient noise, right before
// `v_cmpx_gt_f32 exec, v4, v7` (0x9c) discards the pixel.
&[
    (0xd42a_2d8a_9d2c_954a, 0x98), // PS_Cable_Deferred_da99eb95
    (0xff25_dd14_b2e3_c94b, 0x98), // PS_Cable_Deferred_3fc24fd1
]
