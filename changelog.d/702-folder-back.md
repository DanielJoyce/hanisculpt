### Fixed: the autosave comes back when its folder does

If the autosave's folder was gone, or could not be written any more, while the
application ran, the autosave went off until the next start and nothing said so.
The status line now says it once, and the autosave tries again every two minutes
or so.
