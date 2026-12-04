# Tag reference

Tag reference draft for `pixscrub tag`, using ExifTool tag names.

## Common tags (recommended across formats)

These XMP tags generally provide the best portability across formats:

- `XMP:Creator`
- `XMP:Title`
- `XMP:Description`
- `XMP:Subject` (lists supported)
- `XMP:Keywords` (lists supported)
- `XMP:Rights`
- `XMP:Rating`
- `XMP:CreateDate`
- `XMP:ModifyDate`

Example `tags.toml`:

```toml
[tags]
"XMP:Creator" = "Your Name"
"XMP:Title" = "Image title"
"XMP:Description" = "Short description"
"XMP:Subject" = ["one", "two", "three"]
```

## JPEG / JPG (`.jpeg`, `.jpg`)

JPEG generally offers the most flexibility: EXIF, IPTC, XMP and comments.

### Common EXIF tags
- `EXIF:Artist`
- `EXIF:ImageDescription`
- `EXIF:Copyright`
- `EXIF:DateTimeOriginal`
- `EXIF:CreateDate`
- `EXIF:ModifyDate`
- `EXIF:UserComment`
- `EXIF:XPKeywords`

### Common IPTC tags
- `IPTC:ObjectName`
- `IPTC:Caption-Abstract`
- `IPTC:Keywords` (multiple values)
- `IPTC:By-line`
- `IPTC:CopyrightNotice`
- `IPTC:Source`

### Common XMP tags
- `XMP:Creator`
- `XMP:Title`
- `XMP:Description`
- `XMP:Subject`
- `XMP:Rating`

### Comment
- `Comment`

## PNG (`.png`)

For PNG, XMP and standard PNG text fields are usually the most reliable choice.

### Recommended XMP tags
- `XMP:Creator`
- `XMP:Title`
- `XMP:Description`
- `XMP:Subject`
- `XMP:Rights`

### PNG text fields
- `PNG:Title`
- `PNG:Author`
- `PNG:Description`
- `PNG:Copyright`
- `PNG:Comment`
- `PNG:Software`
- `PNG:CreationTime`

## WEBP (`.webp`)

WebP generally uses container blocks for EXIF/XMP/ICC.

### Recommended XMP tags
- `XMP:Creator`
- `XMP:Title`
- `XMP:Description`
- `XMP:Subject`
- `XMP:Rights`

### EXIF (for a compatible baseline)
- `EXIF:Artist`
- `EXIF:ImageDescription`
- `EXIF:DateTimeOriginal`
- `EXIF:Copyright`

## HEIC (`.heic`)

For HEIC/HEIF, prefer XMP and EXIF where supported.

### Recommended XMP tags
- `XMP:Creator`
- `XMP:Title`
- `XMP:Description`
- `XMP:Subject`
- `XMP:Rights`

### Common EXIF tags
- `EXIF:Artist`
- `EXIF:ImageDescription`
- `EXIF:DateTimeOriginal`
- `EXIF:CreateDate`
- `EXIF:ModifyDate`
- `EXIF:Copyright`

## Practical notes

- For multivalued fields, use TOML arrays; pixscrub expands them into repeated `-TAG=value` assignments.
- Prefer XMP for the best portability across formats.
- Viewers and editors may support the same tag differently.

## Uncertainties to check before batch processing

- Whether some PNG/HEIC fields can be written depends on the ExifTool version and the individual file.
- Before using production profiles, check tags on representative files:
  - `pixscrub tag <path> ...`
  - `pixscrub inspect <path> --json`
  - review `items[].error` in `pixscrub_report.json`
