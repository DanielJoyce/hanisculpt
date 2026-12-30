### Fixed: a stroke after a drybrush or a sponge could stop the window for many seconds

Pressed, undone or with another brush chosen while a drybrush's or a sponge's stroke
still waited for the shape to be read, the application read the shape of the whole
sculpt there and then: 15 to 26 seconds on a ball of 60 mm across at 0.1 mm with a
wash over it. It reads what is under that stroke, and the rest goes on while you work.
