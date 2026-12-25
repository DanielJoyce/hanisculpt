### Changed: a large model waits less when you mask or let go of the brush

On a large detailed model with a mask or paint, each move of a mask stroke or
of a masked *Move* counted the whole mask for the per cent on the mask card, and
each release looked through all of the mask and the paint. Both now look only at
what the stroke changed. With overhangs shown, the release is quicker as well,
but for a thin flat body.
