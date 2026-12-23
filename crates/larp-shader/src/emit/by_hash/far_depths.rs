// The entries of `by_hash::FAR_DEPTHS`: data only, read by the code there (which says what
// an entry means); not part of the translator's identity (`crate::sources`): each
// program's cache key takes what applies to it (`crate::emit::rules_for`).
//
// Ported 2026-12-23 from Pina Colada v2.PINA.33 (GPL-3.0), by crsN (nightlight fix).
&[
    // CS_DistanceWindowEmissivesCulling: the nearest of four depth pyramid samples a distant
    // facade's lit windows are tested against, on each of its two paths (the second fills the
    // complementary list). Far away the coarse pyramid holds the facade itself, and the test
    // drops all its windows at once. With the far plane in its place both paths keep to the
    // frustum test, the lists stay disjoint, and the raster depth test still hides what is hidden.
    (0xa1f6_cdf8_8749_60a9, &[0xd00, 0xe74]),
]
