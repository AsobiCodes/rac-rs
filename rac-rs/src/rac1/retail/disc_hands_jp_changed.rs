//! rac1 hands whose JP code CHANGED but whose hook is right on the JP function (scratch_jp/rc1/tools/gen_hands_changed_jp.py):
//! vendor_any / panel_any (vendor.rs: read arguments and LV_JP fields only), ryno_search_any (aim.rs: answers "no target").
//! (PAL entry, PAL hash) -> (JP entry, JP end, JP hash) as disc_hands_jp.rs `HANDS_JP`. Facts about the disc, no disc bytes.
// Generated file: edit scratch_jp/rc1/tools/gen_hands_changed_jp.py instead.

/// Sorted by (PAL entry, PAL hash).
#[rustfmt::skip]
pub static HANDS_JP_CHANGED: &[(u32, u64, u32, u32, u64)] = &[
	(0x287cf0, 0xbb97fdfec3377a56, 0x28a3b8, 0x28af60, 0x5c7660de6008ae25), // vendor_any 3
	(0x2892f0, 0x619a10a1b502f7c8, 0x28b9e0, 0x28c588, 0x18b4ca7d1f340460), // vendor_any 15
	(0x28a938, 0x038bef7b9812d4da, 0x28cdc8, 0x28d020, 0x87f4a6825d85ca65), // panel_any 3
	(0x28bea0, 0x9a2c5e387447170d, 0x28e568, 0x28f110, 0x0f2df52207405bde), // vendor_any 10
	(0x28bf38, 0x012e247c8d296cc2, 0x28e3f0, 0x28e648, 0x0cf9de50820e34d5), // panel_any 15
	(0x28c298, 0x7ae01c6fb48a8497, 0x28ea00, 0x28f5a8, 0xad6998b4b2a31da4), // vendor_any 4
	(0x28eae8, 0xbc9488fefcabd3be, 0x290f78, 0x2911d0, 0xfe4d6a2613ae9e99), // panel_any 10
	(0x28eee0, 0xd2277184ec7a49f4, 0x291410, 0x291668, 0x39e97eed533ec727), // panel_any 4
	(0x293600, 0xcf69f57a4007fa15, 0x295de0, 0x296988, 0x97c6f5ae591d0668), // vendor_any 17
	(0x2942f8, 0x2aa49f9f01647b71, 0x296a58, 0x297600, 0x58347b9cac175a20), // vendor_any 16
	(0x296248, 0x544008046b6e7ace, 0x2987f0, 0x298a48, 0xf91faff3e6a2e369), // panel_any 17
	(0x296f40, 0x9419f3426a452f3e, 0x299468, 0x2996c0, 0x1ceb2ffe43ecc7b9), // panel_any 16
	(0x29abb0, 0xaf382dae97cf4c38, 0x29d2a8, 0x29de50, 0x00a930e2d077b53b), // vendor_any 2
	(0x29af50, 0x4266de7473b54af2, 0x29d640, 0x29e1e8, 0x5686aaaca49777f7), // vendor_any 18
	(0x29b420, 0x5d652cf21c35d259, 0x29db58, 0x29e700, 0x2a4ef5e36f04281e), // vendor_any 0
	(0x29d7f8, 0x112c42d79929b93e, 0x29fcb8, 0x29ff10, 0xeb106072bd8a6191), // panel_any 2
	(0x29db98, 0xee3015a510bd5f9e, 0x2a0050, 0x2a02a8, 0x6ac95b181f5af579), // panel_any 18
	(0x29e068, 0x1ee811931e15f55c, 0x2a0568, 0x2a07c0, 0x3c57a111f9f7e6db), // panel_any 0
	(0x2a17d0, 0xcea6ee7999563110, 0x2a3ea8, 0x2a4a50, 0x88638b14e18ec01f), // vendor_any 14
	(0x2a37c8, 0x6e756ea0012926b6, 0x2a5e98, 0x2a6a40, 0x9f9f246f2184a957), // vendor_any 8
	(0x2a4418, 0xfb61a5a646bf7d70, 0x2a68b8, 0x2a6b10, 0xdbb35ac17e2ddd47), // panel_any 14
	(0x2a5a30, 0x9dd1a4428139d8c4, 0x2a80f8, 0x2a8ca0, 0xc059a8d1637d7dcf), // vendor_any 13
	(0x2a6410, 0xf4ecb42f04e84c64, 0x2a88a8, 0x2a8b00, 0x781fb25ee14ce7cb), // panel_any 8
	(0x2a8498, 0xa25e08cd794bc70e, 0x2aab50, 0x2ab6f8, 0x28533e539e31fe85), // vendor_any 6
	(0x2a8678, 0x6664f1b1432e325e, 0x2aab08, 0x2aad60, 0xdc017d8fea790f39), // panel_any 13
	(0x2ab0e0, 0x4b542ac452fe8c24, 0x2ad560, 0x2ad7b8, 0xf80cef0eb5210097), // panel_any 6
	(0x2af118, 0x8f72f2c61fcb86bf, 0x2b17e8, 0x2b2390, 0x4267a8fff3b7c312), // vendor_any 1
	(0x2b1c30, 0x0beaccc7af202967, 0x2b4388, 0x2b4f30, 0xe8ca7a0fa626d520), // vendor_any 12
	(0x2b1d60, 0x59f5a881917c8548, 0x2b41f8, 0x2b4450, 0x885f822ef330e617), // panel_any 1
	(0x2b4878, 0x23775d795f670fc8, 0x2b6d98, 0x2b6ff0, 0x35d4d284664a8117), // panel_any 12
	(0x2b7cf0, 0x3d0862204ea80e95, 0x2ba428, 0x2bafd0, 0xae1bb5573f981b1a), // vendor_any 9
	(0x2ba938, 0x3a6a2d4d0250ab1c, 0x2bce38, 0x2bd090, 0x4dbfa71e8c37bbff), // panel_any 9
	(0x2bd950, 0xe445f9e2a794f710, 0x2bff40, 0x2c0248, 0xc37d59f59dffe9e1), // ryno_search_any 3
	(0x2be2a0, 0xddd885bb87774932, 0x2c0968, 0x2c1510, 0xc5264f91701784a9), // vendor_any 11
	(0x2beea0, 0x464d99a4cf04dbbc, 0x2c1490, 0x2c1798, 0x1a9e6bbc99cf621d), // ryno_search_any 10
	(0x2c0ee8, 0x65ba6d8e175348fe, 0x2c3378, 0x2c35d0, 0xa14a1f5a163708d9), // panel_any 11
	(0x2c2048, 0x607dc78cd65c5a34, 0x2c4730, 0x2c52d8, 0x3a5310a10fbc25bb), // vendor_any 7
	(0x2c3b58, 0x6713e38fc64e0494, 0x2c6248, 0x2c6df0, 0xb8caca6435f0a4d9), // vendor_any 5
	(0x2c4c90, 0xc6d3fbfeb1da8fbe, 0x2c7140, 0x2c7398, 0x6d15983c157dcb11), // panel_any 7
	(0x2c67a0, 0xe86765feed5f57fe, 0x2c8c58, 0x2c8eb0, 0x58833bb15daf5351), // panel_any 5
	(0x2c7430, 0xb7e19c076bc963d8, 0x2c9ab8, 0x2c9dc0, 0xdffecc31e59c19e3), // ryno_search_any 16
	(0x2c83e8, 0x87ed1df922d3b9a4, 0x2caa78, 0x2cad80, 0x879f93894282ef4d), // ryno_search_any 4
	(0x2cbb88, 0xd3f371c0eaf1c330, 0x2ce1a0, 0x2ce4a8, 0x2304d96304aeb3f7), // ryno_search_any 15
	(0x2cbd08, 0x4a12bb0debbe1250, 0x2ce368, 0x2ce670, 0xa9a55777d52cb001), // ryno_search_any 0
	(0x2cc530, 0x7531bd351f3a2cf4, 0x2cec38, 0x2cef40, 0x8613d979d8a5bca7), // ryno_search_any 17
	(0x2cd1d0, 0xb19fdb99ece2d0c4, 0x2cf7f0, 0x2cfaf8, 0xa25c6a520f3ef791), // ryno_search_any 2
	(0x2ce7d0, 0xf66a10c90855fc8a, 0x2d0de8, 0x2d10f0, 0xb7dab0a76b6e95c5), // ryno_search_any 18
	(0x2d9c00, 0xed28badc487026c2, 0x2dc1e0, 0x2dc4e8, 0xe0d6c7ebae38094b), // ryno_search_any 6
	(0x2e0588, 0xf9b12258bb94eb82, 0x2e2b88, 0x2e2e90, 0xcf5869ab8ea8e9ab), // ryno_search_any 14
	(0x2e44e8, 0x77871220ec7c226e, 0x2e6ae0, 0x2e6de8, 0x8896347f76fff951), // ryno_search_any 1
	(0x2e4f18, 0x6c9201c1985eaa12, 0x2e7510, 0x2e7818, 0x9575a3c40be9f50d), // ryno_search_any 8
	(0x2ed2b8, 0x7f55eaf997ef77ae, 0x2ef938, 0x2efc40, 0x9524c050a232b4b7), // ryno_search_any 12
	(0x2eda28, 0x3efb7a7498a14dca, 0x2f00f0, 0x2f03f8, 0xbd5baf262eeeb397), // ryno_search_any 13
	(0x2efde8, 0x7f673ec51f422b08, 0x2f2448, 0x2f2750, 0xa3b9452780e3fdd9), // ryno_search_any 9
	(0x2f3118, 0xbe66bdd3d3269402, 0x2f5708, 0x2f5a10, 0x009f21af8655a75f), // ryno_search_any 11
	(0x2f6000, 0xf68701332a22c968, 0x2f8610, 0x2f8918, 0x031f1365f363b6f9), // ryno_search_any 7
	(0x2f84d0, 0x5cfeb7eab51783b8, 0x2faae8, 0x2fadf0, 0x95ea9e9a6bd33727), // ryno_search_any 5
];
