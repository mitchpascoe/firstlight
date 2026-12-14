# Firstlight

A terminal app for browsing space telescope images and setting them as your macOS wallpaper.

Sources:

- **Roman**: NASA's Nancy Grace Roman Space Telescope, from the science.nasa.gov image releases. The first six images came out on 7 December 2026.
- **Webb**: the ESA/Webb archive at esawebb.org.

Every image shows its credit line. Check the terms at each source before you republish an image.

## Setup

```
cargo build --release
```

If the build stops at `ratatui-image`, install chafa (`brew install chafa`).

## Browse

```
cargo run --release
```

- `j`/`k` move, `g`/`G` first and last
- `enter` set the wallpaper on all desktops
- `tab` switch between all, Roman and Webb
- `/` filter by title, `esc` clears it
- `t` jump to the pick of the day, `r` jump to a random image
- `q` quit

The list appears at once from the last saved catalogue, then refreshes. With no connection it shows the saved list.

## Without the browser

```
firstlight today [roman|webb]    # a release from the last 3 days, else one image a day
firstlight latest [roman|webb]
firstlight random [roman|webb]
firstlight list [roman|webb]
```

`firstlight today` suits a daily launchd job or a login item: you get a new first light the day it is released, and a different image every other day.

## Tests

```
cargo test
```

The tests replay real pages saved in `tests/fixtures/` through the whole app. They never touch the network or the wallpaper.
