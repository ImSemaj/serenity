import type { MediaFile, Track } from '../shared/tracks'

export interface StreamDto {
  Type: string
  Index: number
  Codec?: string
  Profile?: string
  Language?: string
  Title?: string
  DisplayTitle?: string
  Channels?: number
  Width?: number
  Height?: number
  IsDefault?: boolean
  IsForced?: boolean
  IsExternal?: boolean
  IsHearingImpaired?: boolean
}

export interface SourceDto {
  Id: string
  Size?: number
  MediaStreams?: StreamDto[]
}

const VIDEO: Record<string, string> = { h264: 'H.264', hevc: 'HEVC', av1: 'AV1', vp9: 'VP9', mpeg2video: 'MPEG-2', mpeg4: 'MPEG-4', vc1: 'VC-1' }
const AUDIO: Record<string, string> = { eac3: 'Dolby Digital Plus', ac3: 'Dolby Digital', truehd: 'Dolby TrueHD', dts: 'DTS', aac: 'AAC', flac: 'FLAC', opus: 'Opus', mp3: 'MP3', vorbis: 'Vorbis' }
const SUBTITLES: Record<string, string> = { ass: 'ASS', ssa: 'ASS', subrip: 'SRT', srt: 'SRT', mov_text: 'text', webvtt: 'VTT', vtt: 'VTT', pgssub: 'PGS', hdmv_pgs_subtitle: 'PGS', dvdsub: 'DVD', dvd_subtitle: 'DVD' }
const CHANNELS: Record<number, string> = { 1: 'mono', 2: 'stereo', 6: '5.1', 8: '7.1' }
/** Older three-letter codes that the system's own list of names doesn't know. */
const OLD_CODES: Record<string, string> = { fre: 'fr', ger: 'de', chi: 'zh', dut: 'nl', gre: 'el', per: 'fa', rum: 'ro', cze: 'cs', slo: 'sk', ice: 'is', may: 'ms' }

const names = new Intl.DisplayNames('en', { type: 'language', fallback: 'none' })

export function languageName(code: string): string {
  if (!code) return 'Unknown language'
  try {
    return names.of(OLD_CODES[code] ?? code) ?? code.toUpperCase()
  } catch {
    return code.toUpperCase()
  }
}

const known = (language?: string) => (!language || ['und', 'mul', 'zxx', 'mis'].includes(language.toLowerCase()) ? '' : language.toLowerCase())
const named = (names: Record<string, string>, codec = '') => names[codec.toLowerCase()] ?? codec.toUpperCase()

/** What's in a file, in words. */
export function fileFrom({ Size, MediaStreams = [] }: SourceDto): MediaFile {
  const video = MediaStreams.find((stream) => stream.Type === 'Video')
  const tracks = MediaStreams.map(trackFrom).filter((track) => track !== undefined)
  return {
    quality: [video && resolution(video), video?.Codec && named(VIDEO, video.Codec), Size && size(Size)].filter(Boolean).join(', '),
    // Tracks inside the file first, in the file's own order.
    tracks: tracks.sort((a, b) => Number(a.external) - Number(b.external) || a.index - b.index),
  }
}

function trackFrom(stream: StreamDto): Track | undefined {
  const title = stream.Title?.trim() ?? ''
  const base = { index: stream.Index, language: known(stream.Language), external: stream.IsExternal ?? false, isDefault: stream.IsDefault ?? false, styled: false }
  const language = languageName(base.language)
  if (stream.Type === 'Audio' && !stream.IsExternal) {
    const extra = /comment|descri/i.test(title)
    const codec = /dts-hd ma/i.test(stream.Profile ?? '') ? 'DTS-HD MA' : named(AUDIO, stream.Codec)
    const sound = [codec, stream.Channels && (CHANNELS[stream.Channels] ?? `${stream.Channels} channels`), /atmos/i.test(`${stream.Profile} ${title}`) && 'Atmos'].filter(Boolean).join(' ')
    return { ...base, kind: 'audio', partial: extra, label: [language, extra && title, sound].filter(Boolean).join(', ') }
  }
  if (stream.Type === 'Subtitle') {
    const partial = stream.IsForced === true || /\b(signs?|songs?|forced|commentary)\b/i.test(title)
    // Most titles just repeat the language or the format.
    const note = title && !plainTitle(title, language) ? title : stream.IsForced ? 'forced' : stream.IsHearingImpaired ? 'SDH' : ''
    return { ...base, kind: 'subtitles', partial, styled: /^(ass|ssa)$/i.test(stream.Codec ?? ''), label: [`${language} subtitles`, note, named(SUBTITLES, stream.Codec)].filter(Boolean).join(', ') }
  }
  return undefined
}

const plainTitle = (title: string, language: string) => {
  const rest = title.toLowerCase().replaceAll(language.toLowerCase(), '').replace(/\b(ass|srt|subrip|pgs|subtitles?|full)\b|[^\p{L}\p{N}]/gu, '')
  return rest === ''
}

/** Wide films have fewer lines than their name suggests, so either side can decide. */
function resolution({ Width = 0, Height = 0 }: StreamDto): string {
  if (Width >= 3200 || Height >= 1800) return '4K'
  if (Width >= 2400 || Height >= 1300) return '1440p'
  if (Width >= 1800 || Height >= 1000) return '1080p'
  if (Width >= 1200 || Height >= 700) return '720p'
  return Height ? `${Height}p` : ''
}

const size = (bytes: number) => (bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(bytes / 1e6))} MB`)
