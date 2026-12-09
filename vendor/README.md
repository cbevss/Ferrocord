# Vendored libraries

These are copies of upstream crates with small Ferrocord changes, used via
`[patch.crates-io]` in `Cargo.toml`.

- `songbird` 0.6.1 (https://github.com/serenity-rs/songbird). Changes:
  decrypting incoming DAVE audio that carries RTP header extensions, and
  sending H264 video for Go Live screen sharing (`src/driver/video.rs`).
- `serenity-voice-model` 0.3.0 (https://github.com/serenity-rs/serenity).
  Changes: video fields in Identify, Ready and Select Protocol.

Both are under the ISC licence:

```
ISC License

Copyright (c) the Songbird and Serenity contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
```
