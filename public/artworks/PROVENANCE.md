# Artwork Provenance — *Solis & Shadow* (Demonstration Exhibition)

All twelve plates displayed in `EXHIBITION_WORKS` ([`src/catalog.rs`](../../src/catalog.rs)) reference self-hosted `public/artworks/plate-*.jpg` files so WebGL2 textures load from the same origin without third-party CORS failures:

| Plate | File | Title | Category |
| --- | --- | --- | --- |
| 01 | `public/artworks/plate-09.jpg` | *Cadmium Amber Prism* | Optics |
| 02 | `public/artworks/plate-10.jpg` | *Crystalline Flora Study* | Optics |
| 03 | `public/artworks/plate-01.jpg` | *Basalt Monolith IV* | Stone |
| 04 | `public/artworks/plate-11.jpg` | *Dichroic Emerald Intersection* | Optics |
| 05 | `public/artworks/plate-02.jpg` | *Burnished Vessel No. 7* | Metal |
| 06 | `public/artworks/plate-12.jpg` | *Prismatic Crystal Lens* | Optics |
| 07 | `public/artworks/plate-03.jpg` | *Fluted Glass Equilibrium* | Optics |
| 08 | `public/artworks/plate-05.jpg` | *Suspended Silk Fold* | Light & Silk |
| 09 | `public/artworks/plate-06.jpg` | *Charred Cedar & Brass* | Metal |
| 10 | `public/artworks/plate-04.jpg` | *Mezzotint Horizon* | Light & Silk |
| 11 | `public/artworks/plate-07.jpg` | *Caldera Ridge Nocturne* | Stone |
| 12 | `public/artworks/plate-08.jpg` | *Oculus Shaft, 17:40* | Stone |

All artist names, exhibition rooms, dimensions, and monograph notes in [`src/catalog.rs`](../../src/catalog.rs) are demonstration exhibition metadata. Replace the image files under `public/artworks/` and matching entries in `EXHIBITION_WORKS` (and `public/videos/`) to curate a custom collection.
