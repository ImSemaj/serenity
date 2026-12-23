import { expect, it } from 'vitest'
import { artPath, artUrl } from '../src/main/art'
import { shadeOf } from '../src/main/shade'
import { languagesFor } from '../src/shared/defaults'

it('turns page addresses into Jellyfin ones, and nothing else', () => {
  expect(artPath(`${artUrl('abc', 'Backdrop', 't/1')}?w=600`)).toBe('/Items/abc/Images/Backdrop?tag=t%2F1&quality=90&maxWidth=600')
  for (const bad of ['https://example.com/image/a/Primary/t', 'serenity-art://other/a/Primary/t', 'serenity-art://image/a/Users/t', 'serenity-art://image/a/Primary', 'serenity-art://image/../../Users/a/b/c', 'nonsense']) {
    expect(artPath(bad), bad).toBeUndefined()
  }
})

const paint = (...colors: [number, number, number, number][]) => Uint8Array.from(colors.flatMap(([count, r, g, b]) => Array.from({ length: count }, () => [b, g, r, 255]).flat()))
const parts = (shade: string) => /hsl\((\d+) (\d+)% (\d+)%\)/.exec(shade)!.slice(1).map(Number) as [number, number, number]

it('takes the picture’s main color and keeps it dark', () => {
  const [sunset] = parts(shadeOf(paint([60, 230, 120, 60], [20, 40, 60, 160], [20, 255, 255, 255])))
  expect(sunset).toBeGreaterThan(10)
  expect(sunset).toBeLessThan(30)
  const [snow, , lightness] = parts(shadeOf(paint([90, 225, 235, 250], [10, 180, 40, 40])))
  expect(snow === 0 || snow > 190).toBe(true)
  expect(lightness).toBeLessThanOrEqual(13) // Never a pale window, even for snow.
})
it('handles red, which sits at both ends of the color wheel', () => {
  const [red] = parts(shadeOf(paint([50, 200, 30, 45], [50, 200, 45, 30])))
  expect(red < 12 || red > 348).toBe(true)
})
it('stays neutral for black and white pictures', () => expect(shadeOf(paint([50, 20, 20, 20], [50, 200, 200, 200]))).toBe('hsl(210 12% 11%)'))

it('picks languages by library, whatever the accents', () => {
  expect(languagesFor('Anime')).toEqual({ audio: 'jpn', subtitles: 'eng' })
  expect(languagesFor('Séries Françaises')).toEqual({ audio: 'fre', subtitles: 'fre' })
  expect(languagesFor('Something new')).toEqual({ audio: '', subtitles: 'eng' })
})
