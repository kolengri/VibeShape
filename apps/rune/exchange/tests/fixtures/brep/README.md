# ASCII OCCT shape fixtures

`block.brep` and `edged_block.brep` are the unmodified shape members
`Block.Shape.brp` and `EdgedBlock.Shape.brp` from SolidCraft's generated
`block.FCStd` and `edged_block.FCStd` fixtures, pinned at commit
`3e72c48cab23928618506027d7832d0477d56b56`. The open source fixture generator
scripts are in `crates/io/src/native_cad/fixtures` at that revision.

The admitted block is a 10 × 20 × 30 mm exact solid. The second fixture
adds loose standalone edges to a solid and must be rejected.

[SolidCraft fixture sources](https://github.com/tangency-labs/solidcraft/tree/3e72c48cab23928618506027d7832d0477d56b56/crates/io/src/native_cad/fixtures)
