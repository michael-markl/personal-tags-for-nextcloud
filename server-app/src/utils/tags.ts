/*!
 * SPDX-FileCopyrightText: 2026 Personal tags contributors
 * SPDX-License-Identifier: AGPL-3.0-or-later
 */

import type { INode } from '@nextcloud/files'

import { NODE_ATTRIBUTE } from '../constants.ts'

/**
 * The tags of a node as delivered by the WebDAV property.
 *
 * The property holds a JSON array; anything else counts as no tags.
 *
 * @param node - The node
 */
export function getNodeTags(node: INode): string[] {
	const raw = node.attributes?.[NODE_ATTRIBUTE]
	if (Array.isArray(raw)) {
		return raw.filter((tag): tag is string => typeof tag === 'string')
	}
	if (typeof raw !== 'string' || raw === '') {
		return []
	}
	try {
		const parsed: unknown = JSON.parse(raw)
		return Array.isArray(parsed) ? parsed.filter((tag): tag is string => typeof tag === 'string') : []
	} catch {
		return []
	}
}

/**
 * Stores tags on a node in the same format as the WebDAV property.
 *
 * @param node - The node
 * @param tags - The tags
 */
export function setNodeTags(node: INode, tags: string[]): void {
	node.attributes[NODE_ATTRIBUTE] = JSON.stringify(tags)
}

/**
 * Whether a node carries one of the given exact tag names.
 *
 * @param nodeTags - The node's tags
 * @param names - Exact tag names, for example all variants of a visible tag
 */
export function hasAnyTag(nodeTags: string[], names: string[]): boolean {
	return nodeTags.some((tag) => names.includes(tag))
}

/**
 * Checks whether a new tag is already on the file.
 *
 * With case-insensitive display a tag that differs only in case from an existing one counts as present.
 * The comparison uses `toLocaleLowerCase()`, which is close to but not the same as the server's full
 * Unicode case folding; it only decides whether to send a request, never what is stored.
 *
 * @param existing - The file's tags
 * @param tag - The tag to add
 * @param caseInsensitive - Whether case is ignored
 */
export function isAlreadyTagged(existing: string[], tag: string, caseInsensitive: boolean): boolean {
	if (!caseInsensitive) {
		return existing.includes(tag)
	}
	const folded = tag.toLocaleLowerCase()
	return existing.some((other) => other.toLocaleLowerCase() === folded)
}

/** Prefixes that mark system tags in local file managers. */
export const RESERVED_PREFIXES = ['shared:', 'hidden:']

/**
 * Validates a tag the way the server does, so the interface can explain the problem before sending.
 *
 * @param tag - The tag, already trimmed by the caller if wanted
 * @return an error message, or null if the tag is valid
 */
export function validateTag(tag: string): string | null {
	if (tag === '') {
		return 'empty'
	}
	if (/^[\t\n\v\f\r\x85\p{Z}]|[\t\n\v\f\r\x85\p{Z}]$/u.test(tag)) {
		return 'outer-whitespace'
	}
	if (/[\n\r\0]/.test(tag)) {
		return 'line-break'
	}
	if (tag.includes(',')) {
		return 'comma'
	}
	if (RESERVED_PREFIXES.some((prefix) => tag.toLowerCase().startsWith(prefix))) {
		return 'reserved-prefix'
	}
	if (new TextEncoder().encode(tag.normalize('NFC')).length > 255) {
		return 'too-long'
	}
	return null
}
