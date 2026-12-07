/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import axios from '@nextcloud/axios'
import { generateOcsUrl } from '@nextcloud/router'

export interface VisibleTag {
	/** The variant shown for the tag */
	name: string
	/** Number of accessible files with the tag (or any of its variants) */
	count: number
	/** All exact tag names that belong to this entry; more than one only with case-insensitive display */
	variants: string[]
}

export interface TaggedFile {
	id: number
	path: string
	name: string
	type: 'file' | 'dir'
	mimetype: string
	size: number
	mtime: number
	etag: string
	permissions: number
	tags: string[]
}

export interface PersonalTags {
	tags: string[]
	revision: number
}

export type CaseChoice = 'default' | 'on' | 'off'

export interface Settings {
	choice: CaseChoice
	default: boolean
	caseInsensitive: boolean
}

interface OcsResponse<T> {
	ocs: { data: T }
}

const url = (path: string) => generateOcsUrl('/apps/personal_tags/api/v1' + path)

/** The tags that at least one accessible file of the user has. */
export async function fetchVisibleTags(): Promise<VisibleTag[]> {
	const response = await axios.get<OcsResponse<{ tags: VisibleTag[] }>>(url('/tags'))
	return response.data.ocs.data.tags
}

/** The accessible files with a tag; all pages. */
export async function fetchFilesWithTag(tag: string): Promise<TaggedFile[]> {
	const files: TaggedFile[] = []
	// Nextcloud rejects a limit above 500.
	const limit = 500
	for (let offset = 0; ; offset += limit) {
		const response = await axios.get<OcsResponse<{ total: number, files: TaggedFile[] }>>(url('/tag-files'), {
			params: { tag, limit, offset },
		})
		const page = response.data.ocs.data
		files.push(...page.files)
		if (page.files.length === 0 || files.length >= page.total) {
			return files
		}
	}
}

export async function fetchPersonalTags(fileId: number): Promise<PersonalTags> {
	const response = await axios.get<OcsResponse<PersonalTags>>(url(`/files/${fileId}/tags`))
	return response.data.ocs.data
}

/** Adds and removes tags atomically on the server and returns the resulting tags. */
export async function changePersonalTags(fileId: number, add: string[], remove: string[]): Promise<PersonalTags> {
	const response = await axios.patch<OcsResponse<PersonalTags>>(url(`/files/${fileId}/tags`), { add, remove })
	return response.data.ocs.data
}

export async function fetchSettings(): Promise<Settings> {
	const response = await axios.get<OcsResponse<Settings>>(url('/settings'))
	return response.data.ocs.data
}

export async function saveChoice(choice: CaseChoice): Promise<Settings> {
	const response = await axios.put<OcsResponse<Settings>>(url('/settings'), { choice })
	return response.data.ocs.data
}

export async function saveDefault(caseInsensitive: boolean): Promise<boolean> {
	const response = await axios.put<OcsResponse<{ default: boolean }>>(url('/settings/default'), { caseInsensitive })
	return response.data.ocs.data.default
}
