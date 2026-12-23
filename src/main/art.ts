import type { Images } from '../shared/types'

/**
 * Pictures reach the page through this address instead of the server's own,
 * so the page never needs to know the server or the sign-in.
 */
export const ART_SCHEME = 'serenity-art'

export type ImageType = 'Primary' | 'Backdrop' | 'Logo' | 'Thumb'

const TYPES = new Set<string>(['Primary', 'Backdrop', 'Logo', 'Thumb'])

export const artUrl = (itemId: string, type: ImageType, tag: string) =>
  `${ART_SCHEME}://image/${encodeURIComponent(itemId)}/${type}/${encodeURIComponent(tag)}`

/** Turns a page address into the matching Jellyfin path, or undefined when it isn't one of ours. */
export function artPath(address: string, forceJpeg = false): string | undefined {
  const url = URL.canParse(address) ? new URL(address) : undefined
  if (url?.protocol !== `${ART_SCHEME}:` || url.host !== 'image') return undefined
  const [id, type, tag, ...rest] = url.pathname.slice(1).split('/')
  if (!id || !type || !tag || rest.length || !TYPES.has(type)) return undefined
  const query = new URLSearchParams({ tag: decodeURIComponent(tag), quality: '90' })
  const width = Number(url.searchParams.get('w'))
  if (width > 0) query.set('maxWidth', String(Math.min(3840, Math.ceil(width))))
  if (forceJpeg) query.set('format', 'Jpg')
  return `/Items/${id}/Images/${type}?${query}`
}

export interface ItemImages {
  Id: string
  Type: string
  ImageTags?: Record<string, string>
  BackdropImageTags?: string[]
  ParentBackdropItemId?: string
  ParentBackdropImageTags?: string[]
  ParentLogoItemId?: string
  ParentLogoImageTag?: string
  ParentThumbItemId?: string
  ParentThumbImageTag?: string
  SeriesId?: string
  SeriesPrimaryImageTag?: string
}

const url = (id: string | undefined, type: ImageType, tag: string | undefined) => (id && tag ? artUrl(id, type, tag) : undefined)

/** Episodes borrow the show's poster, logo and backdrop. */
export function imagesFor(item: ItemImages): Images {
  const own = item.ImageTags ?? {}
  const episode = item.Type === 'Episode'
  return {
    poster: episode ? url(item.SeriesId, 'Primary', item.SeriesPrimaryImageTag) : url(item.Id, 'Primary', own.Primary),
    backdrop: url(item.Id, 'Backdrop', item.BackdropImageTags?.[0]) ?? url(item.ParentBackdropItemId, 'Backdrop', item.ParentBackdropImageTags?.[0]),
    logo: url(item.Id, 'Logo', own.Logo) ?? url(item.ParentLogoItemId, 'Logo', item.ParentLogoImageTag),
    still: (episode ? url(item.Id, 'Primary', own.Primary) : undefined) ?? url(item.Id, 'Thumb', own.Thumb) ?? url(item.ParentThumbItemId, 'Thumb', item.ParentThumbImageTag),
  }
}
