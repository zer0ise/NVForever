# Does the office ceiling light glow in the colour of the light it names?

Priority: P3
Needs: Tale of Two Wastelands (or Fallout 3) at `GermPoliceHQ01`, unattended, screenshots
Spec: #3035; docs/spec-notes/world.md §8 (External emittance)

**What NVForever does now** [observed: `fnvtool nif decode`, `fnvtool esm decode`, the picture at the report's place]:
the light over (1640, 280, 6944) (`offrmlight02b.nif`, reference 0x9E702 of Fallout3.esm)
shows its frame, its ribs and dark tubes. The model has four shapes, all opaque, none of them
a cover over the ribs.

- Shape `:2` has a glow colour of its own that flickers for 2.3 s and ends at black
  (controller flags 76: played once and held), so it goes dark soon after the cell loads.
- Shape `:0` has a glow map and External Emittance (shader flags bit 29), but a black
  emissive colour, and all four keys of its colour controller are black. The reference names
  the light `OfficeLightKeyCool` (0x0003C2DB) as its emittance source. NVForever multiplies
  the shape's colour by the source's, so it stays black. The Strip's neon had the same
  pattern (#10359); its fix, #10379, leaves out shapes whose emissive colour a controller
  drives, so it does not light this one.

The original may light `:0` from the source [hypothesis]; the lamp would then look empty
only in ours.

**Steps**: `coc GermPoliceHQ01`, stand at (1722, 283, 6721), heading 300, looking up 45 degrees.
Screenshots at 1 s, 5 s and 20 s, with the Pip-Boy light off and on.

**Report**: whether part of the lamp glows steadily in the source's colour (a pale, cool
white) at 5 s and 20 s, and which part; whether another part flickers, and whether it then
stays dark or goes on; whether anything closes the space between the ribs.

**What it decides**: a steady glow means a source also lights a shape whose controller holds
its emissive colour at black, and #10379's exclusion is too wide. A dark lamp means the
exclusion is right and the lamp looks as the data has it.
