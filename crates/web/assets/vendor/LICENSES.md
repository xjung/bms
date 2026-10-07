# What this folder carries, and under what terms

The page used to fetch its stylesheet and its fonts from two content delivery
networks every time it opened. It carries them instead: the ledger is a local
program holding one person's money, and it has no business telling a third
party when that person looks at it — nor any business being unreadable because
the machine is offline.

Nothing here is this project's work. Each file is below with its copyright and
its licence; `OFL-1.1.txt` beside this file is the full text the three fonts
share.

## pico.min.css

Pico CSS v2.1.1 — <https://picocss.com>
Copyright 2019-2025 — licensed under the MIT Licence.

Fetched from `https://cdn.jsdelivr.net/npm/@picocss/pico@2/css/pico.min.css`.

```
Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies
of the Software, and to permit persons to whom the Software is furnished to do
so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## fonts/inter-*.woff2

Copyright (c) 2016 The Inter Project Authors
(<https://github.com/rsms/inter>) — SIL Open Font License, Version 1.1.

## fonts/jetbrains-mono-*.woff2

Copyright 2020 The JetBrains Mono Project Authors
(<https://github.com/JetBrains/JetBrainsMono>) — SIL Open Font License,
Version 1.1.

## fonts/space-grotesk-*.woff2

Copyright 2020 The Space Grotesk Project Authors
(<https://github.com/floriankarsten/space-grotesk>) — SIL Open Font License,
Version 1.1.

## How they were taken

The `woff2` files are the Latin and Cyrillic subsets Google Fonts serves for
`Inter:wght@400;500;600`, `JetBrains Mono:wght@400;500` and
`Space Grotesk:wght@500;700`. Each family is one variable font per subset, so
one file covers every weight the page asks for, and `fonts.css` beside this
file is that stylesheet with its URLs pointed here.
