# earth

<img src="img/earth.svg" align="left" width="150" height="150">

![Rust](https://img.shields.io/badge/language-Rust-f74c00) ![License](https://img.shields.io/badge/license-Unlicense-green) ![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS-blue) ![Stay Amazing](https://img.shields.io/badge/Stay-Amazing-important) [![Energy class A](https://raw.githubusercontent.com/isene/grade/HEAD/badges/A.svg "Energy class A")](https://github.com/isene/grade#grades-measured)

The Earth through 4.5 billion years, in the terminal.

[Try it in the browser](https://isene.org/fe2o3/try/app.html?a=earth), with
no install (a web page has no network, so no earthquakes there).

<br clear="left"/>

![Six globes, from the molten Earth to today](img/globes.jpg)

A globe you turn and move through time. The continents drift on the old
maps, rocks from space hit, life comes and goes in the great
extinctions, people walk out of Africa, and empires grow and fall. Today's
globe shows the earthquakes of the past week.

In glass, or any terminal that shows images, the globe is real pixels;
elsewhere each character cell shows two pixels, one above the other.

Part of the [Fe₂O₃ suite](https://isene.org/fe2o3/). Built on
[crust](https://github.com/isene/crust) (panes) and
[glow](https://github.com/isene/glow) (pictures).

## Screenshots

Today, with the week's earthquakes as rings:

![Today's Earth with the earthquakes of the week](img/screen-today.jpg)

66 million years ago, the asteroid that ended the dinosaurs:

![Chicxulub on the map of 66 million years ago](img/screen-chicxulub.jpg)

20,000 years ago, at the peak of the last ice age, with the routes of
Homo sapiens into America:

![The ice sheets over North America 20,000 years ago](img/screen-iceage.jpg)

1279 AD, the Mongol Empire and its neighbours:

![The states of 1279 AD, with the Mongol Empire](img/screen-mongols.jpg)

252 million years ago, Pangaea and the Great Dying:

![Pangaea at the Great Dying, 252 million years ago](img/screen-pangaea.jpg)

## Keys

| Key | Action |
|---|---|
| `←` `→` | back / forward in time, about a twentieth of the time back each step |
| `PgUp` `PgDn` | ten times as far back / ten times nearer |
| `Home` `End` | the Earth forming / today |
| `↑` `↓` | the event before / after, with the globe turned to it |
| `Shift` + arrows | turn the globe |
| `+` `-` | zoom in / out, up to eight times, with finer borders and more names |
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

`earth --find chicxulub` opens on an event or a time, as `/` does.
`earth --png FILE --when 66Ma --size 120x50` writes a globe to a PNG
file, with `--find TEXT` for an event, `--at LAT,LON` to turn it and
`--zoom N` to come closer.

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

## Energy

The energy badge at the top works like the label on a fridge.
[grade](https://github.com/isene/grade#grades-measured) measured earth while nobody used the laptop. It used under 0.1 mW, which is class A.
The classes run from A, under 1 mW, to G, over 300 mW.

## License

Public domain (Unlicense). The old maps and the states keep their own
CC BY 4.0 licence, with the credits above.
