import { describe, expect, it } from 'vitest'
import { fileFrom, type StreamDto } from '../src/main/media-file'
import { chooseTracks } from '../src/shared/tracks'

const audio = (Index: number, Language: string, more: Partial<StreamDto> = {}): StreamDto => ({ Type: 'Audio', Index, Language, Codec: 'eac3', Channels: 6, ...more })
const sub = (Index: number, Language: string, more: Partial<StreamDto> = {}): StreamDto => ({ Type: 'Subtitle', Index, Language, Codec: 'ass', ...more })
const read = (...MediaStreams: StreamDto[]) => fileFrom({ Id: 's', MediaStreams }).tracks
const choose = (tracks: ReturnType<typeof read>, audio: string, subtitles: string, picks = {}) => {
  const chosen = chooseTracks(tracks, { audio, subtitles }, picks)
  return [chosen.audio?.index, chosen.subtitles?.index]
}

describe('choosing tracks', () => {
  it('prefers full subtitles over signs and songs, even when those are the default', () =>
    expect(choose(read(audio(1, 'eng', { IsDefault: true }), audio(2, 'jpn'), sub(3, 'eng', { Title: 'Signs & Songs', IsDefault: true }), sub(4, 'eng', { Title: 'Dialogue' })), 'jpn', 'eng')).toEqual([2, 4]))
  it('prefers styled subtitles, even from a separate file next to a plain default', () => {
    const plain = sub(2, 'eng', { Codec: 'subrip', IsDefault: true })
    expect(choose(read(audio(1, 'jpn'), plain, sub(3, 'eng', { IsExternal: true })), 'jpn', 'eng')).toEqual([1, 3])
    expect(choose(read(audio(1, 'jpn'), plain, sub(3, 'eng', { Title: 'Signs & Songs' })), 'jpn', 'eng')).toEqual([1, 2])
    expect(choose(read(audio(1, 'jpn'), plain, sub(3, 'fre')), 'jpn', 'eng')).toEqual([1, 2])
    // The one inside the file has its fonts with it.
    expect(choose(read(audio(1, 'jpn'), sub(2, 'eng', { IsExternal: true }), sub(3, 'eng')), 'jpn', 'eng')).toEqual([1, 3])
  })
  it('takes partial subtitles when there is nothing else', () => expect(choose(read(audio(1, 'jpn'), sub(2, 'eng', { IsForced: true })), 'jpn', 'eng')).toEqual([1, 2]))
  it('doesn’t pick a commentary', () => expect(choose(read(audio(1, 'eng', { Title: 'Commentary with the director' }), audio(2, 'eng')), 'eng', 'off')).toEqual([2, undefined]))
  it('finds a language under any of its codes', () => expect(choose(read(audio(1, 'fra'), sub(2, 'fr-CA')), 'fre', 'fre')).toEqual([1, 2]))
  it('says so when a French film has no French subtitles', () => expect(choose(read(audio(1, 'fre'), sub(2, 'eng')), 'fre', 'fre')).toEqual([1, undefined]))
  it('falls back to the default audio, and to unnamed default subtitles', () => expect(choose(read(audio(1, 'spa'), audio(2, 'ita', { IsDefault: true }), sub(3, 'und', { IsDefault: true })), 'eng', 'eng')).toEqual([2, 3]))
  it('lets a choice by hand win', () => {
    const tracks = read(audio(1, 'eng'), audio(2, 'jpn'), sub(3, 'eng'))
    expect(choose(tracks, 'jpn', 'eng', { audio: 1, subtitles: null })).toEqual([1, undefined])
    expect(choose(tracks, 'jpn', 'off', { subtitles: 3 })).toEqual([2, 3])
    expect(choose(tracks, 'jpn', 'eng', { audio: 99 })).toEqual([2, 3]) // From another file.
  })
})

it('describes tracks in words', () => {
  const labels = read(
    audio(1, 'jpn', { Codec: 'truehd', Channels: 8, Profile: 'Dolby TrueHD + Dolby Atmos' }),
    audio(2, 'fre', { Codec: 'dts', Profile: 'DTS-HD MA' }),
    audio(3, 'eng', { Title: 'Surround 5.1' }),
    sub(4, 'eng', { Title: 'English' }),
    sub(5, 'eng', { Title: 'Signs & Songs' }),
    sub(6, 'fre', { Codec: 'PGSSUB', IsForced: true }),
    sub(7, 'eng', { Codec: 'subrip', IsHearingImpaired: true, IsExternal: true }),
    sub(8, ''),
  ).map((track) => track.label)
  expect(labels).toEqual([
    'Japanese, Dolby TrueHD 7.1 Atmos', 'French, DTS-HD MA 5.1', 'English, Dolby Digital Plus 5.1',
    'English subtitles, ASS', 'English subtitles, Signs & Songs, ASS', 'French subtitles, forced, PGS', 'Unknown language subtitles, ASS', 'English subtitles, SDH, SRT',
  ])
})

it('names the quality from the width, because wide films have fewer lines', () => {
  const quality = (Width: number, Height: number) => fileFrom({ Id: 's', MediaStreams: [{ Type: 'Video', Index: 0, Codec: 'hevc', Width, Height }] }).quality
  expect([quality(1920, 800), quality(3840, 1600), quality(1440, 1080), quality(1280, 536), quality(720, 480)]).toEqual(['1080p, HEVC', '4K, HEVC', '1080p, HEVC', '720p, HEVC', '480p, HEVC'])
})
