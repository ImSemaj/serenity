import { expect, it } from 'vitest'
import { installCommand, mpvHelp } from '../src/main/find-mpv'
import { systemEnv } from '../src/main/mpv'

it('starts mpv without the Linux package’s own libraries', () => {
  const env = systemEnv({ APPDIR: '/tmp/.mount_a', PATH: '/tmp/.mount_a:/tmp/.mount_a/usr/sbin:/usr/bin', LD_LIBRARY_PATH: '/tmp/.mount_a/usr/lib', XDG_DATA_DIRS: '/tmp/.mount_a/usr/share/:/usr/share/', HOME: '/home/j' })
  expect(env).toEqual({ APPDIR: '/tmp/.mount_a', PATH: '/usr/bin', XDG_DATA_DIRS: '/usr/share/', HOME: '/home/j' })
})

it('changes nothing elsewhere', () => {
  const env = { PATH: 'C:\\Windows' }
  expect(systemEnv(env)).toBe(env)
})

it('knows how each kind of Linux installs mpv', async () => {
  const command = (...lines: string[]) => installCommand(lines.join('\n'))
  expect(command('NAME="CachyOS Linux"', 'ID=cachyos', 'ID_LIKE=arch')).toBe('sudo pacman -S mpv')
  expect(command('ID=linuxmint', 'ID_LIKE="ubuntu debian"')).toBe('sudo apt install mpv')
  expect(command('ID=fedora')).toBe('sudo dnf install mpv')
  expect(command('ID=bazzite', 'ID_LIKE="fedora"', "OSTREE_VERSION='44'")).toBe('rpm-ostree install mpv')
  expect(command('ID=nixos')).toBeUndefined()
  expect(await mpvHelp('win32')).toContain('Install Serenity again')
})
