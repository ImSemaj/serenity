import type { SerenityApi } from '../../shared/types'

declare global {
  interface Window {
    serenity: SerenityApi
  }
}
