/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import type { ContentsWithRoot, INode } from '@nextcloud/files'
import type { TaggedFile, VisibleTag } from './api.ts'

import { getCurrentUser } from '@nextcloud/auth'
import { File, Folder, Permission } from '@nextcloud/files'
import { getRemoteURL, getRootPath } from '@nextcloud/files/dav'
import { NODE_ATTRIBUTE } from '../constants.ts'
import { fetchFilesWithTag, fetchVisibleTags } from './api.ts'

/** Root of the virtual folders the view shows, one per tag. */
export const VIEW_ROOT = '/personal-tags'

function owner(): string {
	return getCurrentUser()?.uid ?? 'anonymous'
}

/**
 * A numeric ID for a tag's virtual folder.
 *
 * The files app needs one for folders below the view root. Negative numbers never clash with
 * file IDs and are not treated as real IDs by the files library.
 *
 * @param name - The tag name
 */
export function tagFolderId(name: string): number {
	// 32-bit FNV-1a
	let hash = 0x811c9dc5
	for (const byte of new TextEncoder().encode(name)) {
		hash = Math.imul(hash ^ byte, 0x01000193) >>> 0
	}
	return -(hash + 1)
}

/**
 * A virtual folder standing for a tag.
 *
 * @param tag - The visible tag
 */
export function tagToFolder(tag: VisibleTag): Folder {
	return new Folder({
		id: tagFolderId(tag.name),
		source: `${getRemoteURL()}${VIEW_ROOT}/${encodeURIComponent(tag.name)}`,
		root: VIEW_ROOT,
		owner: owner(),
		displayname: tag.name,
		permissions: Permission.READ,
		attributes: { 'is-personal-tag': true, 'personal-tag-count': tag.count },
	})
}

/**
 * A node for a tagged file, built from the API response without another WebDAV request.
 *
 * The files library expects an unencoded source: it derives the name and path from it and
 * encodes it itself for requests.
 *
 * @param file - The file as returned by the API
 */
export function taggedFileToNode(file: TaggedFile): INode {
	const data = {
		id: file.id,
		source: `${getRemoteURL()}${getRootPath()}${file.path}`,
		root: getRootPath(),
		owner: owner(),
		mime: file.mimetype,
		mtime: new Date(file.mtime * 1000),
		size: file.size,
		permissions: file.permissions,
		attributes: { etag: file.etag, [NODE_ATTRIBUTE]: JSON.stringify(file.tags) },
	}
	return file.type === 'dir' ? new Folder(data) : new File(data)
}

/**
 * Contents of the "Personal tags" view: the tags at the root, the files of one tag below it.
 *
 * @param path - "/" or "/<tag>"
 */
export async function getContents(path = '/'): Promise<ContentsWithRoot> {
	const tags = await fetchVisibleTags()
	if (path === '/' || path === '') {
		return {
			folder: new Folder({
				source: `${getRemoteURL()}${VIEW_ROOT}`,
				root: VIEW_ROOT,
				owner: owner(),
				permissions: Permission.NONE,
			}),
			contents: tags.map(tagToFolder),
		}
	}

	const name = decodeURIComponent(path.replace(/^\//, ''))
	const tag = tags.find((candidate) => candidate.name === name)
	if (!tag) {
		throw new Error('Personal tag not found')
	}
	const files = await fetchFilesWithTag(tag.name)
	return { folder: tagToFolder(tag), contents: files.map(taggedFileToNode) }
}
