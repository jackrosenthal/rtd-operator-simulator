# People: Sources

| Material | Author | License | Source |
| --- | --- | --- | --- |
| Base mesh, clothing cage, eyes, teeth, tongue, eyelashes, rig, weights, and shape targets, condensed into `body.bin` | MakeHuman Community | CC0 1.0 | [makehumancommunity/mpfb2](https://github.com/makehumancommunity/mpfb2) at `30c159e4632ce72a6c0c6ec9650987cf432608cc` |

Only MPFB's CC0 assets are used, and not the GPL and AGPL code; `LICENSE.md`
in the repository draws the line.  To rebuild
`body.bin` and the textures:

```sh
git clone https://github.com/makehumancommunity/mpfb2
uv run assets/people/build.py mpfb2
uv run assets/people/paint.py mpfb2
```

`paint.py` computes every texture from the base mesh's shape and noise.
`rtd-people` generates clothing, hair, shoes, belongings, and motion.
