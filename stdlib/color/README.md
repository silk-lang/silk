# Color

Use `std.color` for tagged colors, straight RGBA and linear-light compositing. The module re-exports `std.color.spaces` and `std.color.rgba`. For byte operations on packed pixels, import `std.color.packed` separately.

```silk
import std.color { Color, ColorSpace, Interpolation }

fn borderPixel() -> u32 {
  var brand = Color.fromHex(0x3366cc)
  var border = brand.mix(Color.white(), 0.5, Interpolation.new(ColorSpace.Oklab))
  var visible = border.toRgba()
  return visible.toU32()
}
```

## Coordinates and conversion

`Color.new(space, x, y, z, alpha)` stores three f64 coordinates in `components` and a separate straight `alpha`. Use `Color.fromHex(0xRRGGBB)`, `Color.fromHexAlpha(0xRRGGBBAA)` or `Color.parseHex(text)`. Parsing accepts three, four, six or eight digits with an optional leading `#` and returns an option.

| ColorSpace | Coordinates |
| --- | --- |
| Srgb, SrgbLinear, DisplayP3, A98Rgb, ProphotoRgb, Rec2020 | Red, green and blue from 0 to 1 inside the gamut |
| XyzD50, XyzD65 | X, Y and Z with reference white Y equal to 1 |
| Lab, Lch | D50 lightness from 0 to 100 followed by a and b or chroma and hue |
| Oklab, Oklch | Lightness from 0 to 1 followed by a and b or chroma and hue |
| Hsl, Hwb | Hue in degrees, then saturation and lightness or whiteness and blackness as fractions |

All hues are in degrees. As in [Silk](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/color) under the [MIT license](../LICENSE-silk), Rec2020 uses a 2.4 display gamma. Conversion uses the [CSS Color 4 matrices](https://www.w3.org/TR/css-color-4/#color-conversion-code) and Bradford adaptation for D50.

* `color.to(space)` converts without clipping. Display P3 red converted to sRGB, for example, has a red coordinate above 1. A same-space conversion preserves all values.
* `color.inGamut(space)` tests RGB bounds with a 1e-9 tolerance. `color.toGamut(space)` maps out-of-gamut colors with the CSS local MINDE algorithm. It searches Oklch chroma and measures the distance to clipping in Oklab. HSL and HWB use the sRGB gamut. XYZ, Lab and Oklab and their polar forms are unbounded.
* `color.toRgba()` and `color.toLinearRgba()` map into the respective sRGB gamut and clamp alpha, treating missing alpha as opaque. `Color.fromRgba` and `Color.fromLinearRgba` tag the channels without converting.
* NaN encodes a missing component. `color.isMissing(index)` tests coordinates 0 through 2. Changing space resolves missing coordinates to zero and preserves alpha. Achromatic colors converted into polar spaces have a missing hue.

## Mixing and contrast

`color.mix(other, t, Interpolation.new(space))` uses premultiplied channels and the shorter hue arc. Hue is never premultiplied. Missing coordinates can borrow the other endpoint's value. Use `Interpolation.withHue(space, method)` with `HueInterpolation.Shorter`, `Longer`, `Increasing` or `Decreasing` to choose an arc.

`lighten`, `darken`, `saturate`, `desaturate`, `rotateHue` and `grayscale` adjust Oklch coordinates and return the original space. Lightness and chroma changes are additive. `invert` operates on displayable sRGB. `deltaEOK` compares perceptual distance in Oklab. `approxEquals` compares coordinates in the same space and handles hue wrapping and missing pairs.

`relativeLuminance` and `contrastRatio` use the WCAG formula and ignore alpha. Composite translucent layers over the intended background first. For linear blending, call `toLinearRgba()`, then `premultiply()`, then `foreground.over(background)` with both layers premultiplied. Convert the result with `unpremultiply()` and `srgb()` before packing with `toU32()` in straight 0xRRGGBBAA order.
