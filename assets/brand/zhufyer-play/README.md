# Zhufyer Play brand

The studio behind Rus Launcher (the studio name since 0.5.2). The Rus Launcher "R" stays
the app's own logo and icon; these files are the studio's.

| File | Use |
| --- | --- |
| `zhufyer-play-mark-original.webp`, `zhufyer-play-logotype-original.webp` | originals as delivered, transparent |
| `zhufyer-play-mark.png` | mark, trimmed and centred on a square transparent canvas (760 px) |
| `zhufyer-play-mark-{512,256,128,64,32}.png` | mark at fixed sizes |
| `zhufyer-play-mark-tile.png`, `-tile-256.png` | mark on a dark rounded tile, safe on any background |
| `zhufyer-play.ico` | mark, 16 to 256 px |
| `zhufyer-play-logotype.png`, `-{1200,640,320}.png` | logotype, trimmed; white + lime, for dark backgrounds |
| `zhufyer-play-logotype-on-light.png`, `-on-light-1200.png` | logotype for light backgrounds (dark + deep lime) |

In the app the bundled copies live in `rus-launcher/assets/launcher/brand/zhufyer-play-*.png` and
`gate-install/assets/zhufyer-play-*.png`, sized at about twice the size they are drawn (egui draws
with linear filtering and no mipmaps).
