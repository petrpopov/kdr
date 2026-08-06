//! M7.3: which body part a hit lands on -- `sub_584AF0`, and the armour column it selects.
//!
//! This is the ONLY randomness a landed shot spends. Damage itself has no spread at all (recon note
//! `0x5BA9C0`: neither PRNG is called anywhere in the damage path), so the variation an armoured
//! target shows comes entirely from which of the four armour columns this roll picks.
//!
//! # The thresholds are engine defaults, not shipped data
//!
//! `sub_531020` (the `Scripts/pol/unit_inv.txt` reader) can override them through the keys
//! `head_hit_prb`, `hands_hit_prb`, `legs_hit_prb` and `body_hit_prb` -- but the shipped file has no
//! `*_hit_prb` row at all (measured: zero matches across its 39 rows), so the values the game
//! actually runs are the ones sitting in `.data`, read here byte for byte:
//!
//! | global | VA | bytes | value | key |
//! |---|---|---|---|---|
//! | `dword_703EFC` | `0x703EFC` | `CD CC CC 3D` | `0.1` | `head_hit_prb` |
//! | `dword_703F00` | `0x703F00` | `CD CC 4C 3E` | `0.2` | `hands_hit_prb` |
//! | `dword_703F04` | `0x703F04` | `9A 99 99 3E` | `0.3` | `legs_hit_prb` |
//!
//! `body_hit_prb` exists as a key and fills its own global, but `sub_584AF0` never reads it: the
//! body is whatever is left over.
//!
//! # The roll, and the order that is easy to get wrong
//!
//! Disassembler-grade (`0x584AF0..0x584B53`). One float draw, then three `comiss`/`jb` tests
//! against running sums, every boundary NON-strict in favour of the smaller code:
//!
//! ```text
//! roll <= 0.1              -> 1   head
//! 0.1 < roll <= 0.3        -> 3   hands
//! 0.3 < roll <= 0.6        -> 4   legs
//! roll >  0.6              -> 2   body
//! ```
//!
//! ⚠️ The codes run `1, 3, 4, 2` as the roll rises, NOT `1, 2, 3, 4`. Reading the decompiler's
//! output naively gives the wrong order; the disassembly is what settles it.
//!
//! # Code to armour column
//!
//! `sub_537790`'s switch, cross-checked a second, independent way: `armors.txt`'s loader
//! (`sub_53E580`) reads the record's fields strictly in file order `+108 -> +112 -> +120 -> +116`,
//! and the shipped header runs `... weight body legs hands head rear_amplify ...`. Both chains
//! agree.
//!
//! | code | zone | armour field |
//! |---|---|---|
//! | 1 | head | `+116` |
//! | 2 | body | `+108` |
//! | 3 | hands | `+120` |
//! | 4 | legs | `+112` |
