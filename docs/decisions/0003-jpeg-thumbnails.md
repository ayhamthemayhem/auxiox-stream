# 0003 — Serve JPEG images in M1; WebP and AVIF later

- Status: accepted for M1; revisit in M2
- Date: 2026-12-15
- Requirements: §2.1 stack table ("`image`, `fast_image_resize`; outputs WebP and AVIF"), API-004

## Context

The stack table says images are output as WebP and AVIF. In M1 the images are album covers
from embedded art and folder files, resized to 64–1024 px.

- The `image` crate (0.25) encodes WebP losslessly only. A lossless cover is several times
  larger than a JPEG that looks the same, which defeats the point of WebP.
- Lossy AVIF needs an AV1 encoder (`rav1e`, through `image`'s `avif` feature, or `ravif`).
  It adds a large dependency to every release target, and encoding is slow on the small ARM
  machines §1.3 targets, while a first scan of 50k tracks can bring in thousands of covers.
- Every browser target in §1.3 decodes JPEG.

## Decision

`GET /api/v1/images/{id}` returns JPEG (quality 85, Catmull-Rom resize) for every size. The
`format` query parameter already accepts `jpeg`, `webp` and `avif`, so clients written now keep
working, but in M1 the response is always `image/jpeg`. The resized images are cached on disk
under `<data_dir>/cache/images`, keyed by image ID and size, and are served with
`Cache-Control: private, max-age=31536000, immutable`. An image's ID changes when its content
does.

## Consequences

- Covers are larger than lossy WebP or AVIF would be at the same visual quality. That matters
  most for offline downloads in M4.
- To decide in M2, when artist and label images arrive: lossy WebP through `libwebp`
  bindings, and AVIF through `ravif` in a background job that encodes ahead of time rather
  than per request. Measure the encode time on a Raspberry Pi 4 first. The cache key
  already includes the size; a format suffix is the only change needed.
