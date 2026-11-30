Application icon: Companion's original mint wind symbol, matching `Icon::Wind`
and `MINT` in `launcher/src/visual.rs`. The header retains the original vector
drawing. Window and executable icons use the same symbol on a transparent background.

`app-icon.svg` records the original vector coordinates and color with padding to
avoid clipping. `app-icon-source.png` is its 1024px raster rendering;
`app-icon.png` is the 256px application image. `app-icon.ico` contains 16, 20, 24,
32, 48, 64, 128 and 256px Windows images. Resizing preserves alpha transparency.

Windows builds require a resource compiler: `windres` for GNU, or `rc.exe` for
MSVC. Set `RC` to override its executable path. The resource is embedded in the
executable; the installed application does not need a resource compiler.
