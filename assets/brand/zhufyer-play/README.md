# Zhufyer Play brand

The studio behind Rus Launcher. Since 0.5.3 it uses the Zhufyer & Staffwind brand kit's
**Zhufyer Play** sub-brand: the venom Z + HUFYER + PLAY, ink `#0A0C19` and venom green `#16C45F`.
The Rus Launcher "R" stays the app's own logo and icon; these files are the studio's.

Plain names are for **dark** backgrounds (the kit's darkmode variants); `-on-light` names are for
light backgrounds. The names are the same as in 0.5.2, so links to them keep working.

| File | Use |
| --- | --- |
| `zhufyer-play-{mark,mark-darkmode,lockup,lockup-darkmode}-original.png` | the brand kit files as delivered, transparent |
| `zhufyer-play-mark.png`, `-mark-{512,256,128,64,32}.png` | venom Z mark, trimmed on a square transparent canvas, for dark backgrounds |
| `zhufyer-play-mark-on-light.png`, `-mark-on-light-{512,256,128}.png` | the mark for light backgrounds |
| `zhufyer-play-mark-tile.png`, `-tile-256.png` | the mark on an ink rounded tile (the kit's dark avatar), safe on any background |
| `zhufyer-play.ico` | the tile, 16 to 256 px |
| `zhufyer-play-logotype.png`, `-logotype-{1200,640,320}.png` | the logotype (Z + HUFYER + PLAY), trimmed, for dark backgrounds |
| `zhufyer-play-logotype-on-light.png`, `-on-light-1200.png` | the logotype for light backgrounds |

In the app the bundled copies live in `rus-launcher/assets/launcher/brand/zhufyer-play-*.png`
(startup logo, About "Made by" card, dock) and `gate-install/assets/zhufyer-play-logotype.png`
(Setup sidebar), sized at two to three times the size they are drawn (egui draws with linear
filtering and no mipmaps).
