# Does the floor of Vault 87 show a black wedge under the Pip-Boy light?

Priority: P3
Needs: Tale of Two Wastelands (or Fallout 3) at `Vault87b`, unattended, screenshots
Spec: #9510; docs/spec-notes/nif.md §6

**What NVForever does now** [observed: `fnvtool nif decode`, the picture at the report's place]:
with the Pip-Boy light on, a thin black triangle lies on the floor by the corner of the wall;
with it off there is none. The hallway piece `vhallsmexsmr01.nif` (reference 0x181B7 of
Fallout3.esm) gives one corner of its flat floor, at world (1536, -2624, 8192), a normal
tilted about 44 degrees, away from the player's place, while the floor beside it points
straight up. The triangles sharing that corner cover the wedge when projected onto the
picture. NVForever lights the floor by the stored normals.

**Steps**: `coc Vault87b`, stand at (1319, -2958, 8193), heading 31, looking down 17 degrees.
One screenshot with the Pip-Boy light off and one with it on.

**Report**: whether the wedge shows with the light on, and how dark it is against the floor
beside it. If it does not show, the original lights this floor by something other than the
stored vertex normal, or its Pip-Boy light shines from another place than ours.
