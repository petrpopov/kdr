# Known Divergences — mll_fs oracle

None. The primary oracle is byte-exact against `Data_unpacked/` (203/203 entries of
`kdr_scripts.pak` match with zero divergence), so there are no tolerated artifacts to
record here. If the direct-call oracle (oracle 2) later surfaces a host-specific
`fs_path`/`mask` edge (e.g. a locale-dependent lowercasing corner), document it here with
a sabotage-checked tolerance — never let a tolerance mask a real value difference.
