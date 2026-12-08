/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import { FileType } from '@nextcloud/files'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { fetchFilesWithTag, fetchVisibleTags } from './api.ts'
import { getContents, tagFolderId, taggedFileToNode, VIEW_ROOT } from './view.ts'

vi.mock('./api.ts', () => ({ fetchVisibleTags: vi.fn(), fetchFilesWithTag: vi.fn() }))
vi.mock('@nextcloud/auth', () => ({ getCurrentUser: () => ({ uid: 'alice' }) }))
vi.mock('@nextcloud/files/dav', () => ({
	getRemoteURL: () => 'https://cloud.example/remote.php/dav',
	getRootPath: () => '/files/alice',
}))

const tags = [
	{ name: 'Work', count: 2, variants: ['Work', 'work'] },
	{ name: 'R&D 2026', count: 1, variants: ['R&D 2026'] },
]

describe('Personal tags view', () => {
	beforeEach(() => {
		vi.mocked(fetchVisibleTags).mockResolvedValue(tags)
	})

	it('lists one folder per tag at the root', async () => {
		const { folder, contents } = await getContents('/')
		expect(folder.root).toBe(VIEW_ROOT)
		expect(contents.map((node) => node.displayname)).toEqual(['Work', 'R&D 2026'])
		expect(contents.every((node) => node.type === FileType.Folder)).toBe(true)
		expect(contents[1].source).toBe('https://cloud.example/remote.php/dav/personal-tags/R%26D%202026')
		expect(contents[1].fileid).toBeLessThan(0)
		expect(contents[1].fileid).toBe(tagFolderId('R&D 2026'))
		expect(contents[0].fileid).not.toBe(contents[1].fileid)
	})

	it('lists the files of a tag', async () => {
		vi.mocked(fetchFilesWithTag).mockResolvedValue([
			{ id: 7, path: '/dir/my file.txt', name: 'my file.txt', type: 'file', mimetype: 'text/plain', size: 3, mtime: 1_700_000_000, etag: 'abc', permissions: 31, tags: ['Work'] },
			{ id: 8, path: '/sub', name: 'sub', type: 'dir', mimetype: 'httpd/unix-directory', size: 0, mtime: 1_700_000_000, etag: 'def', permissions: 31, tags: ['work'] },
		])

		const { folder, contents } = await getContents('/Work')

		expect(folder.displayname).toBe('Work')
		expect(fetchFilesWithTag).toHaveBeenCalledWith('Work')
		expect(contents[0].source).toBe('https://cloud.example/remote.php/dav/files/alice/dir/my file.txt')
		expect(contents[0].encodedSource).toBe('https://cloud.example/remote.php/dav/files/alice/dir/my%20file.txt')
		expect(contents[0].basename).toBe('my file.txt')
		expect(contents[0].path).toBe('/dir/my file.txt')
		expect(contents[0].fileid).toBe(7)
		expect(contents[0].attributes['personal-tags']).toBe('["Work"]')
		expect(contents[1].type).toBe(FileType.Folder)
	})

	it('accepts an encoded tag path', async () => {
		vi.mocked(fetchFilesWithTag).mockResolvedValue([])
		await getContents('/R%26D%202026')
		expect(fetchFilesWithTag).toHaveBeenCalledWith('R&D 2026')
	})

	it('fails for an unknown tag', async () => {
		await expect(getContents('/Nope')).rejects.toThrow('Personal tag not found')
	})

	it('keeps characters that need encoding in names and paths', () => {
		const node = taggedFileToNode({ id: 3, path: '/50% off/R&D #1 ü?.txt', name: 'R&D #1 ü?.txt', type: 'file', mimetype: 'text/plain', size: 1, mtime: 2, etag: 'e', permissions: 1, tags: [] })
		expect(node.basename).toBe('R&D #1 ü?.txt')
		expect(node.displayname).toBe('R&D #1 ü?.txt')
		expect(node.path).toBe('/50% off/R&D #1 ü?.txt')
		expect(node.dirname).toBe('/50% off')
		expect(node.encodedSource).toBe('https://cloud.example/remote.php/dav/files/alice/50%25%20off/R%26D%20%231%20%C3%BC%3F.txt')
	})

	it('converts API timestamps from seconds', () => {
		const node = taggedFileToNode({ id: 1, path: '/a', name: 'a', type: 'file', mimetype: 'text/plain', size: 1, mtime: 2, etag: 'e', permissions: 1, tags: [] })
		expect(node.mtime?.getTime()).toBe(2000)
	})
})
