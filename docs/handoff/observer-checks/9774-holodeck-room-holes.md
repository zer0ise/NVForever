# Does the X-13 VR room dissolve under its own effect shader?

Priority: P2
Needs: the original with Old World Blues, unattended, screenshots
Spec: #9774; docs/spec-notes/effect-shaders.md §7 "Holes"

**What NVForever does now.** The hidden room of the X-13 facility (`NVDLC03X13`, behind
`X13VRRoomDoorREF`) loses its floor, walls and ceiling about 6 to 8 seconds after the
player comes in, and its displays float in a void [observed: our picture at (-16, -36, 1001),
heading 180, 2026-12-30, and three player reports]. The room's script plays `NVDLC03HoloRmShader`
on the shell `nvdlc03x13holorm01.nif` when it loads and when the player walks in, without a
duration. That record's holes go from 255 to 0 over 10 s, and we keep the surface where the holes
texture's alpha is below the value, held at the end [hypothesis]. The numbers are the ones
records without a holes texture carry too; what is special here is that the shell is a still
object, while the death shaders with the same shape play on actors.

**Steps**

1. `coc NVDLC03X13`, then `player.setpos` to (-16, -36, 1001), heading 180. Note the time of
   arrival. Screenshots at 0, 2, 5, 8 and 12 s, then one at 30 s, with nothing moved.
2. Leave to another cell, come back, and take the same six.
3. Save in the room, load that save, and take the same six.
4. On a still object elsewhere (a wall or a large clutter piece, picked by its reference):
   `<ref>.pms effectLaserDisintegration` without a duration. Screenshots at 0, 0.5, 1, 1.5, 3 and 5 s.
5. The same on a living actor who stands still.

**What to report**

- For 1 to 3: is the shell whole at once, does it appear piece by piece, or does it dissolve?
  What is there at 12 and 30 s?
- For 4 and 5: does the target go, does it stay gone, or is it whole again after the record's end
  time (1.4 s)? Does the still object behave as the actor does?

**What the answers decide.** Whole at the end in 5: holes end with the end time for every
record. Gone in 5 but whole in 4: still objects take no holes. Both gone and the room whole: the
room needs another rule (the fill, or the edge width of 0.05). The room gone as well: we are right
and #9774 is how the game is.
