# Do the tile joints and broken plaster of the neoclassical rooms stand out as in ours?

Priority: P3
Needs: Tale of Two Wastelands (or Fallout 3) at `PFallsEulogysPad`, unattended, screenshots
Spec: #3037; docs/spec-notes/nif.md §6

**What NVForever does now** [observed: `fnvtool nif decode`, the picture at the report's place]:
under the Pip-Boy light the joints between the floor tiles are bright thin lines, and lumps of
broken plaster stand off the foot of the wall. Both are in the files: the joints are pale
lines in the floor texture `NeoclassicalMainTile01.dds` and ridges in its normal map, on a flat
floor; the plaster is a strip of the wall piece `neormpittotallwall02.nif` (shape `:3`,
alpha-tested at 200, no blending) that lies 0.18 units above the floor and rises to 5.86 at
the wall.

**Steps**: `coc PFallsEulogysPad`, stand at (1535, -220, 257), heading 65, looking down 25
degrees, the Pip-Boy light on. One screenshot.

**Report**: whether the joints are as bright against the tiles, and whether the plaster's edges
are as hard and stand off the wall in the same way.
