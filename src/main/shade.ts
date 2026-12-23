/**
 * Picks a deep background shade from a picture's pixels (BGRA, as Electron gives them).
 * The lightness is fixed, so white text stays readable even over snow.
 */
export function shadeOf(pixels: Uint8Array): string {
  const bins = Array.from({ length: 24 }, () => ({ weight: 0, x: 0, y: 0, saturation: 0 }))
  let colorful = 0
  const count = pixels.length / 4
  for (let i = 0; i < pixels.length; i += 4) {
    const { h, s, l } = toHsl(pixels[i + 2]!, pixels[i + 1]!, pixels[i]!)
    // Near-black and near-white pixels carry a hue nobody can see.
    const weight = s * (1 - Math.abs(2 * l - 1))
    colorful += weight
    const bin = bins[Math.min(23, Math.floor(h / 15))]!
    bin.weight += weight
    bin.x += weight * Math.cos((h * Math.PI) / 180)
    bin.y += weight * Math.sin((h * Math.PI) / 180)
    bin.saturation += weight * s
  }
  if (!count || colorful / count < 0.02) return 'hsl(210 12% 11%)' // Black and white picture.
  // Neighbours count too, so one color split across two bins still wins.
  const score = (i: number) => bins[i]!.weight + 0.5 * (bins[(i + 1) % 24]!.weight + bins[(i + 23) % 24]!.weight)
  const best = bins[bins.reduce((top, _, i) => (score(i) > score(top) ? i : top), 0)]!
  const hue = (Math.round((Math.atan2(best.y, best.x) * 180) / Math.PI) + 360) % 360
  const saturation = Math.round(Math.min(0.46, Math.max(0.2, (best.saturation / best.weight) * 0.75)) * 100)
  return `hsl(${hue} ${saturation}% 13%)`
}

function toHsl(r8: number, g8: number, b8: number) {
  const [r, g, b] = [r8 / 255, g8 / 255, b8 / 255]
  const max = Math.max(r, g, b)
  const range = max - Math.min(r, g, b)
  const l = max - range / 2
  if (!range) return { h: 0, s: 0, l }
  const turn = max === r ? ((g - b) / range + 6) % 6 : max === g ? (b - r) / range + 2 : (r - g) / range + 4
  return { h: turn * 60, s: range / (1 - Math.abs(2 * l - 1)), l }
}
