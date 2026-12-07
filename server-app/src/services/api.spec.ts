/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import axios from '@nextcloud/axios'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { changePersonalTags, fetchFilesWithTag, fetchVisibleTags, saveChoice } from './api.ts'

vi.mock('@nextcloud/axios', () => ({ default: { get: vi.fn(), patch: vi.fn(), put: vi.fn() } }))
vi.mock('@nextcloud/router', () => ({ generateOcsUrl: (path: string) => `/ocs/v2.php${path}` }))

const ocs = (data: unknown) => ({ data: { ocs: { data } } })

describe('api', () => {
	beforeEach(() => {
		vi.mocked(axios.get).mockReset()
		vi.mocked(axios.patch).mockReset()
		vi.mocked(axios.put).mockReset()
	})

	it('fetches visible tags', async () => {
		vi.mocked(axios.get).mockResolvedValue(ocs({ tags: [{ name: 'a', count: 1, variants: ['a'] }] }))
		expect(await fetchVisibleTags()).toEqual([{ name: 'a', count: 1, variants: ['a'] }])
		expect(axios.get).toHaveBeenCalledWith('/ocs/v2.php/apps/personal_tags/api/v1/tags')
	})

	it('pages through the files of a tag, passing the tag as a query parameter', async () => {
		const file = (id: number) => ({ id, path: `/f${id}`, name: `f${id}`, type: 'file', mimetype: 'text/plain', size: 1, mtime: 1, etag: 'e', permissions: 1, tags: ['a/b'] })
		vi.mocked(axios.get)
			.mockResolvedValueOnce(ocs({ total: 501, files: Array.from({ length: 500 }, (_, i) => file(i)) }))
			.mockResolvedValueOnce(ocs({ total: 501, files: [file(500)] }))

		const files = await fetchFilesWithTag('a/b')

		expect(files).toHaveLength(501)
		expect(axios.get).toHaveBeenNthCalledWith(1, '/ocs/v2.php/apps/personal_tags/api/v1/tag-files', { params: { tag: 'a/b', limit: 500, offset: 0 } })
		expect(axios.get).toHaveBeenNthCalledWith(2, '/ocs/v2.php/apps/personal_tags/api/v1/tag-files', { params: { tag: 'a/b', limit: 500, offset: 500 } })
	})

	it('stops paging when the server returns no more files', async () => {
		vi.mocked(axios.get).mockResolvedValue(ocs({ total: 5, files: [] }))
		expect(await fetchFilesWithTag('a')).toEqual([])
		expect(axios.get).toHaveBeenCalledTimes(1)
	})

	it('sends only additions and removals', async () => {
		vi.mocked(axios.patch).mockResolvedValue(ocs({ tags: ['b'], revision: 3 }))
		expect(await changePersonalTags(42, ['b'], ['a'])).toEqual({ tags: ['b'], revision: 3 })
		expect(axios.patch).toHaveBeenCalledWith('/ocs/v2.php/apps/personal_tags/api/v1/files/42/tags', { add: ['b'], remove: ['a'] })
	})

	it('propagates server errors', async () => {
		vi.mocked(axios.patch).mockRejectedValue(new Error('404'))
		await expect(changePersonalTags(1, ['a'], [])).rejects.toThrow('404')
	})

	it('saves the case choice', async () => {
		vi.mocked(axios.put).mockResolvedValue(ocs({ choice: 'on', default: false, caseInsensitive: true }))
		expect((await saveChoice('on')).caseInsensitive).toBe(true)
		expect(axios.put).toHaveBeenCalledWith('/ocs/v2.php/apps/personal_tags/api/v1/settings', { choice: 'on' })
	})
})
