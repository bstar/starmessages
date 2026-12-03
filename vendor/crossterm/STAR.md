# crossterm for STAR/MESSAGES

crossterm at git revision d4e9929f9a1c4adf91505d54f8527c817ae504cd, the one
starcore pins for its zero-coordinate fix, with one change: OSC 72 (Kitty drag
and drop) and OSC 5522 (Kitty clipboard and paste events) replies arrive whole
as `Event::Osc72` and `Event::Osc5522` instead of as keys. See
`parse_osc72` in `src/event/sys/unix/parse.rs`.
