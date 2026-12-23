import { expect, it } from 'vitest'
import { mergeGenres } from '../src/shared/genres'

const list = (...names: string[]) => mergeGenres(names.map((name, index) => ({ id: String(index), name })))

it('lists a genre once, however it is spelled', () => {
  expect(list('Science Fiction', 'Science-Fiction')).toEqual([{ id: '0,1', name: 'Science Fiction' }])
  expect(list('Science-Fiction', 'sci-fi')).toEqual([{ id: '0,1', name: 'Science Fiction' }])
  expect(list('Comédie', 'Drama', 'Comedy', 'Drame')).toEqual([{ id: '0,2', name: 'Comedy' }, { id: '1,3', name: 'Drama' }])
})
it('leaves different genres alone', () => {
  expect(list('Sci-Fi & Fantasy', 'Fantasy', 'Slice of Life', 'Action', 'Action & Adventure').map(({ name }) => name)).toEqual(['Action', 'Action & Adventure', 'Fantasy', 'Sci-Fi & Fantasy', 'Slice of Life'])
})
