import { expect, it } from 'vitest'
import { systemEnv } from '../src/main/mpv'

it('starts mpv without the Linux package’s own libraries', () => {
  const env = systemEnv({ APPDIR: '/tmp/.mount_a', PATH: '/tmp/.mount_a:/tmp/.mount_a/usr/sbin:/usr/bin', LD_LIBRARY_PATH: '/tmp/.mount_a/usr/lib', XDG_DATA_DIRS: '/tmp/.mount_a/usr/share/:/usr/share/', HOME: '/home/j' })
  expect(env).toEqual({ APPDIR: '/tmp/.mount_a', PATH: '/usr/bin', XDG_DATA_DIRS: '/usr/share/', HOME: '/home/j' })
})

it('changes nothing elsewhere', () => {
  const env = { PATH: 'C:\\Windows' }
  expect(systemEnv(env)).toBe(env)
})
