# Drawing a lift plan in Craneye CAD

Craneye CAD draws the sheet; the engineer owns every number on it. You read the engineer's
documents, write them down in a lift-plan file, and Craneye CAD draws exactly what the file says
and warns where the geometry does not agree with itself. It never works out a load, a capacity or a
utilisation, and it holds no crane models or load charts: do not ask it for any.

Figures supplied by the engineer; not checked by Craneye.

## The five steps

1. **Read the documents yourself.** The load chart, the manufacturer's dimension page, the site
   survey, the weights. Copy numbers as the documents print them.
2. **Write the lift-plan file** (version 1) following `craneye://lift-plan/schema`
   (`lift_plan_schema` returns the same). `craneye://lift-plan/example` is a complete plan. Units are
   fixed: metres and degrees. Every load, weight, capacity, radius figure and utilisation is a
   *figure*: `{"text": "20.1 t", "value": 20.1, "unit": "t", "source": ...}`. The `text` is drawn
   exactly as written, so put the unit in it; `value` is never used to draw anything.
3. **`validate_lift_plan`** and fix every error. Each error names the JSON pointer of its place.
   Do not change a figure to make an error go away: ask the user.
4. **`draw_lift_plan`.** One undo step draws the whole sheet. Tell the user every warning in plain
   words. Never silence a warning by changing a figure, a pose or a dimension so that it matches the
   drawing; a warning is the point of the tool. Drawing the same plan id again redraws it in place;
   `overwritten` lists anything a person had changed by hand.
5. **`export_lift_plan`** (PDF and/or DXF) into the folder the user chose. Where files cannot be
   reached (a browser tab) the files come back in the reply instead.

## Poses

A stage says where each crane stands and how it is posed. `pose` takes `slewDeg` (0 is the
direction the crane faces, anticlockwise), `boomAngleDeg` or `radiusM` (give one: given both, the
crane is drawn by the angle and a `radius_mismatch` warning says what radius the angle makes),
`hookHeightM`, `jibOffsetDeg`, `trolleyM` for a tower crane and `articulationDeg` where a type has
one. A crane type that does not slew keeps its boom straight ahead.

Crane dimensions come from the engineer's own dimension page, in `dims` on the crane (pivot height,
tail swing, outrigger spreads, track length ...). Craneye CAD draws them where you put them and warns
when two of them cannot both be true (an outrigger pad over a wheel, for instance); it does not move
anything.

`loadAt` says where in plan the engineer expects the load. It is checked against the hook, never
moved to it.

## Tandem lifts

Two cranes lift one load when both stage entries name the same `load`. The first crane carries the
rigging; the second crane's rigging hangs from its own hook. Give each crane its own pose; the
`tandem_hooks_not_over_picks` warning says when the second hook is not over the load's pick point.

## Warnings you will see

`radius_mismatch`, `hook_height_unreachable`, `load_not_under_hook`, `tandem_hooks_not_over_picks`,
`rigging_legs_too_short`, `boom_clashes_with_site_object`, `load_clashes_with_site_object`,
`load_below_ground`, `outrigger_station_over_wheel`, and notes about the sheet itself:
`scale_changed_to_fit`, `scale_too_small_to_read`, `table_on_second_sheet`,
`figure_text_shortened_on_sheet`. Report each to the user with the numbers it gives (`stated` and
`drawn`) and let the engineer decide.
