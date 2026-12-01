# earth

The Earth through 4.5 billion years, in the terminal.

![Six globes, from the molten Earth to today](img/globes.jpg)

A globe you turn and move through time. The continents drift on the old
maps, rocks from space hit, life comes and goes in the great
extinctions, people walk out of Africa, and empires grow and fall. Today's
globe shows the earthquakes of the past week.

In glass, or any terminal that shows images, the globe is real pixels;
elsewhere each cell holds two.

Part of the [Fe₂O₃ suite](https://isene.org/fe2o3/). Built on
[crust](https://github.com/isene/crust) (panes) and
[glow](https://github.com/isene/glow) (pictures).

## Keys

| Key | Action |
|---|---|
| `←` `→` | back / forward in time, about a twentieth of the time back each step |
| `PgUp` `PgDn` | ten times as far back / ten times nearer |
| `Home` `End` | the Earth forming / today |
| `↑` `↓` | the event before / after, with the globe turned to it |
| `Shift` + arrows | turn the globe |
| `/` | find an event (`chicxulub`, `toba`, `rome`) or a time (`66 Ma`, `300 ka`, `500 BC`, `1492`) |
| `s` | the states of history on / off |
| `r` | fetch the week's earthquakes again |
| `Ctrl+A` | a Claude session about what the globe shows (`claude` on the PATH); `/exit` comes back |
| `q` | quit |

## What you see

The time runs on a logarithmic scale, so a key press moves as far
through the Cretaceous as through the Middle Ages, by the scale of
each. The bar along the bottom has a dot for each event in its colour,
a ▼ for the time on screen, and the ages of rock in the colours of the
geological chart.

- **Today and the last 2.5 million years:** today's land and sea. In
  the ice ages the sea falls by up to 125 m, the shelves run dry, and
  the ice sheets cover North America and northern Europe.
- **2.5 to 540 million years ago:** the old map nearest in time, one
  for every 5 million years. Before the plants the land is bare rock;
  forests turn it green from about 385 million years ago.
- **Before that:** a sketch, since nobody knows where the land lay.
  The Earth starts molten, gets its oceans, its first small continents,
  its supercontinents, and freezes over in the Snowball Earth.

The events are marked where they happened, on the map of their time:
impacts in orange, extinctions in red, life in green, people in yellow,
history in violet, climate in light blue. About 110 of them, from the
Moon's birth to Chelyabinsk.

From 300,000 years ago the routes of Homo sapiens grow out of Africa
in gold, as far as people had come. From 3400 BC the states of each
year are tinted on the map, each in a colour of its own, with the
biggest named.

The side panel, in a window 90 columns or wider, has the time, the
eon, era, period and epoch, what the map is, the events nearest in
time, and the states or the earthquakes.

The picture is drawn on start, on a key and on a resize. Nothing runs
in between. The earthquakes are fetched when earth opens, at most once
every half hour, and on `r`; never on a timer.

## Install

Release binaries for Linux and macOS are on the
[releases page](https://github.com/isene/earth/releases). Or build:

```bash
git clone https://github.com/isene/crust
git clone https://github.com/isene/glow
git clone https://github.com/isene/earth
cd earth
cargo build --release
```

`earth --png FILE --when 66Ma --size 120x50` writes a globe to a PNG
file, with `--find TEXT` for an event and `--at LAT,LON` to turn it.

## Credits

- Today's heights: NOAA, [ETOPO 2022](https://www.ncei.noaa.gov/products/etopo-global-relief-model). Public domain.
- Today's colours: NASA, Blue Marble. Public domain.
- The old maps: C. R. Scotese and N. M. Wright (2018),
  [PALEOMAP PaleoDEMs](https://zenodo.org/records/5460860). CC BY 4.0.
- Where each event's place was on its old map: the
  [GPlates web service](https://gws.gplates.org/) with the PALEOMAP model.
- The states of history: [Cliopatria](https://github.com/Seshat-Global-History-Databank/cliopatria)
  from the Seshat Global History Databank. CC BY 4.0.
- Earthquakes: the [USGS](https://earthquake.usgs.gov/earthquakes/feed/). Public domain.
- Sea level in the ice ages: after Spratt and Lisiecki (2016).

`tools/prep.py` builds the files in `data/` from these sources.

## License

Public domain (Unlicense). The old maps and the states keep their own
CC BY 4.0 licence, with the credits above.
