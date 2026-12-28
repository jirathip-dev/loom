# 015: a film keeps what is needed to make it again

Status: made with #289, 2026-12-29. It adds no crate, no dependency and no arrow, and changes no crate rule.

A film drawn twice on one Mac had the same frames, but nothing kept what that takes, or noticed when it no longer held.

## The choice

Beside each film lie a lossless master and a record in plain text, and a command draws chosen frames again and holds them to both. The parts are values in
`loom-film`; the binary of a film project writes the files and starts the programs, as before (R10).

- **The master is what the viewer sees, in linear light.** It comes after the tone curve, the grade and the titles, so an MP4 needs only
  `ffmpeg` and no GPU. The light before the tone curve would need `loom-render` for each MP4, and could then not be compared without it.
- **16-bit floats from the GPU, 32-bit floats in EXR.** Eight bits made linear would be a master in name alone. `loom-render` therefore has a second
  kind of offscreen device. `ffmpeg` writes EXR in 32-bit floats without a conversion, and the zeros cost little once they are packed.
- **One file a frame.** Frames that several machines draw can be put together, and one can be replaced or looked at.
- **SHA-256, written here.** Any machine can check it with a program it has. `loom-core` has XXH3, but `loom-film` may not name that crate, and few
  systems come with a program for it.
- **A format of lines and not JSON,** as that would be a new dependency for a page that is read by people first.
- **The same means the same GPU, driver and OS,** not the same machine: rented machines of one kind are one maker. Anything else is held to a visual limit.
- **A mixed set is refused** when its records are joined, before a frame is finished.
- **One exact version of `ffmpeg`,** named in `loom_film::FFMPEG`. A range would let a master and its MP4s change unseen.

## What follows

- A film project fills in the record: its own commit and that of each engine, its seeds, its sample limit and its grain level.
- A film whose tree had changes in no commit says so in its record, with a fingerprint of them. It cannot be made again from the commit alone.
- A record that does not say what drew its frames, or leaves a part of that blank or unknown, is refused, as it could hide a mixed set.
- A record that leaves out what a finished film needs is refused, not told: a film cannot be made again from what is not there.
- The commit is taken by a build script of `loom-film` and not when the film is drawn, as the checkout may have moved on since. Every change in the checkout therefore builds `loom-film` again, which takes seconds.
- `ffmpeg` moving on, as Homebrew does by itself, stops films until `FFMPEG` is changed on purpose.
- Nothing here rents, reaches or sets up another machine, and the visual limit has not been tried on a second GPU.
- The sample limit and the grain level (#287) are one number each for the whole film, with a line of their own. Frames drawn by two levels are a mixed set.
