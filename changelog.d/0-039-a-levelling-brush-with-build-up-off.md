### Fixed: a levelling brush with build-up off could reach where it should not under a tilting pen

With build-up off, a brush that only levels (Flatten, or Clay) lays a
stroke as one layer, which takes at each point the most any dab of the
stroke gives it. When the pen's tilt or pressure changed during the
stroke, a lighter dab with its plane tilted could level or cut places
that the firmer dabs before it had passed over, beyond where the stroke
should have reached. It now reaches only where it should (issue 438).

It costs some speed with a large brush: a stamp of such a stroke at a
radius of 48 voxels takes about 12 ms where it took 7.5 to 9.5 (measured
with `what_a_layer_costs`). At 24 voxels and under it is under 0.1 ms
more, and every other brush is as fast as before.
