# People: Sources

| Material | Author | License | Source |
| --- | --- | --- | --- |
| Base mesh, clothing cage, eyes, teeth, tongue, eyelashes, rig, weights, and shape targets, condensed into `body.bin` | MakeHuman Community | CC0 1.0 | [makehumancommunity/mpfb2](https://github.com/makehumancommunity/mpfb2) at `30c159e4632ce72a6c0c6ec9650987cf432608cc` |
| Avatars and recorded motion, which `rtd-data people` packs into `pack/people.bin` from the files pinned in `rocketbox.toml` | Microsoft | MIT | [microsoft/Microsoft-Rocketbox](https://github.com/microsoft/Microsoft-Rocketbox) at `0943055db6ec570bcef9f2c8b41c9e5467c808f9` |

Only MPFB's CC0 assets are used, and not the GPL and AGPL code; `LICENSE.md`
in the repository draws the line.  To rebuild
`body.bin` and the textures:

```sh
git clone https://github.com/makehumancommunity/mpfb2
uv run assets/people/build.py mpfb2
uv run assets/people/paint.py mpfb2
```

`paint.py` computes every texture from the base mesh's shape and noise.
`rtd-people` generates belongings, hats, boots, and scarves.  Without
`pack/people.bin`, `rtd-people` also generates the bodies, clothes, and hair.

`rocketbox.toml` leaves out the library's soldiers, police officers,
firefighters, and people in swimwear.  The descriptions of the avatars in that
file are ours.  The pack changes the images: garments, skin, and hair lose
their mean color, and stripes and badges on two jackets are covered.

## License of Microsoft Rocketbox

```text
MIT License

Copyright (c) 2020 Microsoft

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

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
