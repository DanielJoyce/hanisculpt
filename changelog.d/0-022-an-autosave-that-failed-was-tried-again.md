### Fixed: an autosave that failed was tried again without a pause

On a full disk it began again as soon as it had failed, for as long as the
window was open, and said nothing. It is now tried again two minutes later
at the soonest, and the status line says once that it failed.
