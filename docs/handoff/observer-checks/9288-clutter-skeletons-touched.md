# Do the original's lying clutter skeletons move when touched, shot or grabbed?

Priority: P2
Needs: a person at the keyboard; video; any save that can reach a clutter skeleton (Tale of
Two Wastelands only for the office of the report)
Spec: #9288, [dead-on-spawn.md](../../spec-notes/dead-on-spawn.md) §5.1

A placed clutter skeleton (`clutter\skeleton\skeletonmale50scasual.nif`,
`skeletonfemale50scasual.nif`) is 16 or 17 bodies in five groups that nothing joins: an
arm, the pelvis with one leg, the other leg, a skull, the torso [observed: `fnvtool nif
decode`]. Its reference's `XRGD` says how it lies.

Ours: every body is held where the `XRGD` puts it (`hold_jointed`), so nothing moves it: the
grab key finds no loose body on it and shots do nothing [observed: player report
R-T5HAGM28 in #9288]. That the original keeps them at rest until touched is a
[hypothesis].

At a lying skeleton: in the Goodsprings cave (`SLGoodspringsCaveINT`) 0x00153170,
0x00153171 and 0x001531F5; with Tale of Two Wastelands also the two in the Dunwich
Building's office (`DunwichBuilding01`, 0x0A035ADD and 0x0A035ADF).

1. **Untouched.** On entering, stand still for 10 s and film it. Does any piece move or
   drop by itself? Does every piece lie on the floor, the pelvis with its leg too? In
   Dunwich: is there a pelvis standing off the floor, left of the two skeletons?
2. **Walked into.** Walk through it. Do the pieces move? All of them, or one group?
3. **Grabbed.** Hold the grab key on the skull, on the torso and on the pelvis. Does the
   piece come along? Does the group it belongs to follow, its joints bending?
4. **Shot.** One pistol shot at the torso, then a grenade beside the skeleton.
5. **Afterwards.** Leave the cell and come back: do the pieces lie where they were left?

Record what is seen without reading a rule into it. Then the same steps in NVForever.

If they move: the bodies have to be let loose, with the joints inside a group kept, and lie
at rest until something touches them (if step 1 says so). If they do not, only the piece
that stands off the floor is left to explain.
