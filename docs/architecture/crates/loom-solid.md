# loom-solid

Solids in millimetres with an exact skin: blocks, round bars, cones, and outlines pulled along an axis or spun round one. A solid gives its volume and bounds, its skin as
triangles, and the bytes of a file for a 3D printer. Why it is made here and how it rounds is decision 028 (`../../decisions/028-solid-shapes.md`).

It depends on no other loom crate and no loom crate depends on it, so a program that does not name it does not build it.

May use: `libm`. Never: another loom crate, files (R10), a clock, a thread, randomness.

## Making and measuring

```rust
pub enum Axis { X, Y, Z }
pub enum SolidError { TooFar, Outline, Round, TooFine }

impl Solid {                                                      // Default is an empty one
    pub fn block(one: [f64; 3], other: [f64; 3]) -> Result<Self, SolidError>;
    pub fn pulled(outline: &[[f64; 2]], axis: Axis, from: f64, to: f64) -> Result<Self, SolidError>;
    pub fn spun(outline: &[[f64; 2]], axis: Axis, centre: [f64; 2], parts: u32) -> Result<Self, SolidError>;
    pub fn bar(from: [f64; 3], to: [f64; 3], radii: [f64; 2], parts: u32) -> Result<Self, SolidError>;

    pub fn moved(&self, by: [f64; 3]) -> Result<Self, SolidError>;
    pub fn turned(&self, round: Axis) -> Self;                    // a quarter
    pub fn mirrored(&self, across: Axis) -> Self;

    pub fn is_empty(&self) -> bool;
    pub fn bounds(&self) -> Option<[[f64; 3]; 2]>;
    pub fn volume(&self) -> f64;
    pub fn mesh(&self) -> Result<Mesh, SolidError>;
}
pub fn circle(centre: [f64; 2], radius: f64, parts: u32) -> Vec<[f64; 2]>;

pub struct Mesh { .. }                                            // nothing outside the crate changes one
impl Mesh {
    pub fn places(&self) -> &[[f64; 3]];                          // as a print file holds them
    pub fn faces(&self) -> &[[u32; 3]];
    pub fn volume(&self) -> f64;
    pub fn report(&self) -> Report;                               // holes, and edges that more than two triangles share
    pub fn stl(&self) -> Vec<u8>;
}
```

- **An outline** lies as an eye sees it that the axis points at: its places are (y, z) along X, (z, x) along Y and (x, y) along Z. It may go round either way and have dents. One that crosses
  or touches itself, or turns back along itself, is refused, and so is anything that would not come out right. Places given twice in a row and places in the middle of a straight edge are left out, but only after
  that was asked. In `spun` a place is (along the axis, distance from it).
- **Round things are made of flat parts**, `parts` to a turn, with their corners on the circle. So they hold a little less than a true circle: 0.04% with 128 parts.
- **Places** are rounded once, to 1/65536 mm, and may lie up to 1024 mm from the origin.
- **Errors:** `TooFar` is a place that is no number or lies farther out. `Outline` is an outline with fewer than three corners, without an area, behind the line it is spun round, or that crosses or touches
  itself. `Round` is something round with fewer than three parts, without a length or a width, or so small that an edge would be under 4 steps of the grid, where rounding would bend it, or with a wall so thin, about one step, that two of its hoops
  share a place on the grid.
  `TooFine` comes from `mesh` alone: parts of the solid lie so close that a print file, which holds `f32`, would make them touch, cross or vanish. Within 256 mm of the origin an `f32` holds every step of the grid, so
  nothing made there is refused but something round whose wall, of about one step, touched or crossed itself on the grid already. At 1000 mm it holds every fourth step, 0.00006 mm.
- **A report** counts the edges with more skin on one side than on the other (`open`, a hole), the edges that more than two triangles share (`crowded`, as where a solid touches itself along a line), the
  triangles without an area (`flat`), the pairs of triangles that share an edge and lie on each other (`folded`), the pairs that touch, cover or cut each other elsewhere (`crossed`) and what could not be laid
  rightly (`forced`). A mesh that `mesh` gives has none of these but the edges that were open or
  crowded in the solid itself, before any rounding.

## Inside

- **`plane`** has flat faces as planes in whole numbers, corners as what three planes share, and the questions asked of them. An `f64` answers first, and whole numbers of up to 384 bits (`wide`)
  where it is in doubt.
  - **No number outgrows its room.** Places keep within 2^26 steps, so a part of a normal stays under 2^56, an offset under 2^83, a corner's numbers under 2^195 and the number they are over under 2^169.
    `front` then needs 253 bits of 256 and `along` 363 of 384.
  - **When an `f64` is sure.** A place read as `f64` is off by less than 2^-24 steps, so two that differ by 2^-22 differ in truth. In `front` the roundings add up to less than a sixteenth of the 2^-48
    of its parts that count as doubt.
- **`solid`**: a skin is a list of flat faces without dents. Two faces in one plane may lie side by side, and a corner of one may lie on the edge of another.
- **`fill`** lays triangles over an outline, or over a flat part of a skin with its holes, by cutting ears. Only a corner that does not turn left can lie in an ear, and one that once turned left always does,
  so the others are never looked at. A hole is let into the nearest ring it can see, which may be another hole. Where several rings touch in a corner, the way goes round the same bit of the inside.
- **`mesh`** gives each place one number, lets in the corners that lie on another face's edge, leaves out the edges within a flat part and fills each flat part.
  - Triangles are laid on the places **as the print file holds them**: each corner is rounded to an `f32` first, and every question after that is answered in whole numbers of 2^-24 mm. So no triangle turns over or
    loses its area on the way to the file.
  - Corners that come to one place are one corner if edges that shrank to nothing join them. If not, a gap has closed or two parts have met, and the solid is refused.
  - It is refused as well if a rim meets itself, a triangle looks away from where its face looked, two triangles lie on each other, or more edges are crowded than were before rounding.
  - Last, each triangle is held against every other one near it (`meet`), in whole numbers of up to 2^112. Two that share an edge may not lie on each other, and two that do not may have no more in common than one
    corner. So two walls that rounding brings together are refused wherever they meet, also where their rims differ.
  - That does not ask whether they touched before rounding. A solid that truly touches itself with a corner or an edge **inside** a face is refused as well. Nothing that can be made so far does; joining (#416) has to
    settle it. One that touches itself in a whole edge or a corner of both sides is kept.
- **`list`**: the numbers within the crate index a `List`, which stops the program at a wrong one. That would be a fault of the crate, and a wrong shape sent to a printer is worse. No number comes from a caller.

## Laws under test

`tests/solid/props.rs` holds, for random solids that are turned, mirrored and moved, that every edge of the mesh is shared by exactly two triangles as a print file holds them, and that the mesh
holds the volume of the solid. Each file is read back as a slicer would: every triangle has an area and looks where the file says. Random outlines on a coarse grid, where edges keep meeting, are
each filled exactly or refused. `src/wide/tests.rs` holds the wide numbers to `i128`.

`src/fill/tests.rs` fills flat parts with long edges, holes, islands and corners where up to four of them touch, and asks that the triangles end where the part ends. `src/mesh/tests.rs` lays a
block whose sides are cut into random sheets with the same twelve triangles. `tests/solid/fine.rs` has bridges, slits, closing mouths, flanges, plates and tubes of a few
steps, near the origin and far from it. `tests/solid/offset.rs` has walls and gaps between faces whose rims differ, and sends lines through the print file to ask that they go in and out of the body by turns.
`src/meet/tests.rs` holds the question of two triangles to a search for a plane that parts them. The weekly `mutants-solid` run judges the whole crate.
