# Changelog

## 0.2.2 (2026-12-01)

- `earth --png` keeps the picture whole under the labels. Before, each
  label left an empty dark bar where the terminal would print its text.

## 0.2.1 (2026-12-01)

- `earth --find TEXT` opens on an event or a time, as `/` does:
  `earth --find chicxulub`, `earth --find "500 BC"`. On the try page,
  `app.html?a=earth&q=chicxulub` does the same.

## 0.2.0 (2026-12-01)

- `+` and `-` zoom in and out, up to eight times, to see small states.
  Zoomed in, the borders are drawn finer, more states get their names,
  and `Shift` and the arrows turn the globe in smaller steps.
- `earth --png` takes `--zoom N`.

## 0.1.2 (2026-12-01)

- A narrow window keeps the time in the top bar and drops the name
  first.

## 0.1.1 (2026-12-01)

- A search for a year that has an event, such as 1279, turns the globe
  to that event.

## 0.1.0 (2026-12-01)

- First release: a globe from 4.54 billion years ago to today, on a
  logarithmic time scale.
- Today's Earth, the ice ages, 109 old maps back to 540 million years
  ago, and a sketch before that.
- About 110 events: impacts, extinctions, life, people, history.
- The routes of Homo sapiens out of Africa, and the states of history
  from 3400 BC.
- The week's earthquakes from the USGS.
- `/` finds an event or a time; `Ctrl+A` opens a Claude session.
- Runs in a web page too, without the earthquakes and Claude.
